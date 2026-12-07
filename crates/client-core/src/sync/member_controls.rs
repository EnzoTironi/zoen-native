//! Review and removal use the existing log/outbox, never a second membership store.
use super::{t, CoreError, Engine, Event, EventBody, Role, SpaceKind, R};
use crate::dto::member_role_name;
use crate::{MemberActionState, SpaceMemberContext};
use sha2::{Digest, Sha256};

fn changed() -> CoreError {
    CoreError::Forbidden {
        reason: t(
            "o participante ou o acesso à conversa mudou",
            "the member or conversation access changed",
        ),
    }
}
impl Engine {
    /// Return the last confirmed event affecting this member's access.
    pub(crate) fn membership_cut(&self, space: &str, identity: &str) -> Option<&Event> {
        self.logs
            .get(space)?
            .events()
            .iter()
            .rev()
            .find(|event| match &event.body {
                EventBody::SpaceCreated { .. } => event.author == identity,
                EventBody::MemberAdded {
                    identity: member, ..
                }
                | EventBody::MemberRemoved { identity: member } => member == identity,
                _ => false,
            })
    }

    /// Confirmed membership plus pending intent are reported separately. The
    /// optimistic disappearance of a person is never a successful removal receipt.
    pub(crate) fn space_member_context(
        &self,
        space: &str,
        member: &str,
        identity: &str,
        device: &str,
    ) -> R<SpaceMemberContext> {
        self.native_surface_owner(identity, device)?;
        if space.is_empty() || space.len() > 256 || member.is_empty() || member.len() > 256 {
            return Err(changed());
        }
        let room = self.space_state(space)?;
        if !matches!(room.kind, SpaceKind::Group | SpaceKind::Community)
            || room.integrity_error.is_some()
            || !self.is_member(space, identity)
        {
            return Err(changed());
        }
        let confirmed = self.receipt_members(space)?;
        let role = |who: &str| {
            confirmed
                .iter()
                .find(|(id, _)| id == who)
                .map(|(_, role)| *role)
        };
        let actor_role = role(identity).ok_or_else(changed)?;
        let target_role = role(member);
        let projected = |who: &str| {
            room.members
                .iter()
                .find(|(id, _)| id == who)
                .map(|(_, role)| *role)
        };
        let actor_cut = self.membership_cut(space, identity);
        let member_cut = self.membership_cut(space, member);
        let pending = self.store.outbox()?;
        let mut updating = false;
        let mut removing = false;
        let mut pending_role = None;
        for row in pending
            .iter()
            .filter(|row| !row.failed && row.event.space == space)
        {
            // A cleanup-delayed confirmed row is not still pending.
            if self.logs.get(space).is_some_and(|log| {
                log.events()
                    .iter()
                    .any(|event| event.client_id == row.event.client_id)
            }) {
                continue;
            }
            match &row.event.body {
                EventBody::SpaceCreated { .. } => updating = true,
                EventBody::MemberAdded {
                    identity: target,
                    role,
                } => {
                    updating = true;
                    if target == member
                        && row.event.author == identity
                        && row.event.device.as_deref() == Some(device)
                    {
                        pending_role = Some(member_role_name(*role));
                    }
                }
                EventBody::MemberRemoved { identity: target } => {
                    updating = true;
                    removing |= target == member;
                }
                _ => {}
            }
        }
        let state = if removing && target_role.is_some() {
            MemberActionState::Removing
        } else if updating {
            MemberActionState::Updating
        } else if target_role.is_some() {
            MemberActionState::Active
        } else {
            MemberActionState::Removed
        };
        let person =
            (target_role.is_some() || projected(member).is_some()).then(|| self.persona(member));
        // Preserve AAC633: confirmed roles plus the real roster, for humans
        // and Readers too. Owner proof and write authority are separate facts.
        let delivery_ready = target_role.is_some()
            && (!self.is_e2e(space)
                || self
                    .mls_status(space)
                    .is_some_and(|(_, _, members)| members.iter().any(|id| id == member)));
        let can_manage_members = matches!(actor_role, Role::Owner | Role::Admin)
            && matches!(projected(identity), Some(Role::Owner | Role::Admin));
        let candidate = (target_role.is_none() && self.identities.contains_key(member))
            .then(|| self.persona(member));
        let can_add = can_manage_members
            && state == MemberActionState::Removed
            && projected(member).is_none()
            && member != identity
            && candidate.is_some();
        // All three controls share the same exact signed-intent/current-cut
        // refusal test. A role/rejoin ABA invalidates old outcomes uniformly.
        let applicable_failure = |row: &store::Pending, require_member: bool| {
            let event = &row.event;
            if !row.failed
                || event.space != space
                || event.author != identity
                || event.device.as_deref() != Some(device)
            {
                return false;
            }
            let (Some(log), Some(seen), Some(actor)) =
                (self.logs.get(space), event.seen.as_ref(), actor_cut)
            else {
                return false;
            };
            event_log::verify_author(event).is_ok()
                && !log.events().iter().any(|e| e.client_id == event.client_id)
                && log
                    .events()
                    .iter()
                    .any(|e| e.seq == seen.seq && e.hash == seen.hash)
                && actor.seq <= seen.seq
                && if require_member {
                    member_cut.is_some_and(|target| target.seq <= seen.seq)
                } else {
                    member_cut.is_none_or(|target| target.seq <= seen.seq)
                }
        };
        let addition_failure = if state == MemberActionState::Removed {
            pending.iter().rev().find(|row| {
                let event = &row.event;
                matches!(&event.body, EventBody::MemberAdded { identity: target, role } if target == member && *role != Role::Owner && actor_role.can_assign(None, *role))
                    && applicable_failure(row, false)
            }).map(|row| row.event.client_id.as_str())
        } else {
            None
        };
        let can_remove = state == MemberActionState::Active
            && member != identity
            && super::spaces::may_remove_member(Some(actor_role), target_role)
            && super::spaces::may_remove_member(projected(identity), projected(member));
        // Failed outbox rows are existing durable dispositions, not new authority.
        // Only this exact native writer, target and still-applicable signed causal
        // membership cut can surface a refusal. Rejoins/role ABA retire old failures.
        let failure = if state == MemberActionState::Active {
            pending.iter().rev().find(|row| {
                let event = &row.event;
                matches!(&event.body, EventBody::MemberRemoved { identity: target } if target == member)
                    && applicable_failure(row, true)
            }).map(|row| row.event.client_id.as_str())
        } else {
            None
        };
        let role_failure = if state == MemberActionState::Active {
            pending
                .iter()
                .rev()
                .find(|row| {
                    matches!(&row.event.body, EventBody::MemberAdded { identity: target, role }
                    if target == member && Some(*role) != target_role && *role != Role::Owner
                        && actor_role.can_assign(target_role, *role))
                        && applicable_failure(row, true)
                })
                .map(|row| row.event.client_id.as_str())
        } else {
            None
        };
        let owned_agent = self.verified_owned_agent(member, identity);
        let review = serde_json::to_vec(&(
            space,
            &room.title,
            identity,
            device,
            member,
            actor_role,
            target_role,
            actor_cut.map(|event| &event.hash),
            member_cut.map(|event| &event.hash),
            (failure, role_failure, &pending_role),
            addition_failure,
            delivery_ready,
            owned_agent,
            candidate
                .as_ref()
                .map(|p| (&p.name, &p.handle, &p.kind, &p.owner_id)),
            state,
            person.as_ref().map(|person| (&person.name, &person.handle)),
        ))
        .map_err(|_| CoreError::Storage {
            message: t(
                "não foi possível verificar o participante",
                "could not verify the member",
            ),
        })?;
        let mut context = SpaceMemberContext {
            identity_id: identity.into(),
            device_id: device.into(),
            space_id: space.into(),
            space_title: room.title.clone(),
            member_id: member.into(),
            member: person,
            role: target_role.map(member_role_name),
            state,
            can_remove,
            can_manage_members,
            can_add,
            owned_agent,
            delivery_ready,
            candidate,
            addition_failed: addition_failure.is_some(),
            removal_failed: failure.is_some(),
            role_options: Vec::new(),
            pending_role,
            role_change_failed: role_failure.is_some(),
            revision: format!("{:x}", Sha256::digest(review)),
        };
        context.role_options = super::member_roles::options(
            &context,
            actor_role,
            target_role,
            projected(identity),
            projected(member),
        )?;
        Ok(context)
    }

    /// A single Engine guard spans current device/permission/review checks and
    /// the normal signed `MemberRemoved` enqueue. No automatic mutation retry.
    pub(crate) fn remove_member_reviewed(
        &mut self,
        space: &str,
        member: &str,
        identity: &str,
        device: &str,
        revision: &str,
    ) -> R<SpaceMemberContext> {
        let current = self.space_member_context(space, member, identity, device)?;
        if !current.can_remove || current.revision != revision {
            return Err(changed());
        }
        self.remove_member(space, member)?;
        self.space_member_context(space, member, identity, device)
    }
}

impl Engine {
    /// Current native actor and membership cut remain guarded through the normal enqueue.
    pub(crate) fn add_member_reviewed(
        &mut self,
        space: &str,
        member: &str,
        identity: &str,
        device: &str,
        revision: &str,
    ) -> R<SpaceMemberContext> {
        let current = self.space_member_context(space, member, identity, device)?;
        if !current.can_add || current.revision != revision {
            return Err(changed());
        }
        let choice = current
            .role_options
            .iter()
            .find(|choice| choice.role == "member")
            .ok_or_else(changed)?;
        self.set_member_role_reviewed(
            space,
            member,
            identity,
            device,
            &choice.revision,
            &choice.role,
        )
    }
    /// Role and current account/device/member cuts are rechecked under one lock.
    /// Neither a queued projection nor an old exact response is a new assignment.
    pub(crate) fn set_member_role_reviewed(
        &mut self,
        space: &str,
        member: &str,
        identity: &str,
        device: &str,
        revision: &str,
        role: &str,
    ) -> R<SpaceMemberContext> {
        let current = self.space_member_context(space, member, identity, device)?;
        if !current
            .role_options
            .iter()
            .any(|choice| choice.role == role && choice.revision == revision)
        {
            return Err(changed());
        }
        let desired = match role {
            "member" => Role::Member,
            "reader" => Role::Reader,
            "admin" => Role::Admin,
            _ => return Err(changed()),
        };
        self.add_member(space, member, desired)?;
        self.space_member_context(space, member, identity, device)
    }

    pub(crate) fn member_candidates(
        &self,
        space: &str,
        query: &str,
        identity: &str,
        device: &str,
    ) -> R<Vec<SpaceMemberContext>> {
        let actor = self.space_member_context(space, identity, identity, device)?;
        if !actor.can_manage_members {
            return Err(changed());
        }
        let query = query.trim().trim_start_matches('@').to_lowercase();
        self.personas()
            .iter()
            .filter(|p| {
                p.id != identity
                    && (query.is_empty()
                        || p.name.to_lowercase().contains(&query)
                        || p.handle.to_lowercase().contains(&query))
            })
            .take(100)
            .map(|p| self.space_member_context(space, &p.id, identity, device))
            .collect()
    }
}
