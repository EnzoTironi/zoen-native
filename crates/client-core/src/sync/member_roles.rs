//! Derived role reviews over the existing membership context and signed outbox.
use super::{CoreError, Role, R};
use crate::dto::member_role_name;
use crate::{MemberActionState, MemberRoleOption, SpaceMemberContext};
use sha2::{Digest, Sha256};

pub(super) fn options(
    context: &SpaceMemberContext,
    actor: Role,
    target: Option<Role>,
    projected_actor: Option<Role>,
    projected_target: Option<Role>,
) -> R<Vec<MemberRoleOption>> {
    let available = match context.state {
        MemberActionState::Active => target.is_some(),
        MemberActionState::Removed => {
            target.is_none() && context.can_add && context.candidate.is_some()
        }
        _ => false,
    };
    if !available
        || context.member_id == context.identity_id
        || target == Some(Role::Owner)
        || projected_target != target
    {
        return Ok(Vec::new());
    }
    [Role::Member, Role::Reader, Role::Admin]
        .into_iter()
        .filter(|desired| {
            Some(*desired) != target
                && actor.can_assign(target, *desired)
                && projected_actor.is_some_and(|actor| actor.can_assign(projected_target, *desired))
        })
        .map(|desired| {
            let role = member_role_name(desired);
            let bytes = serde_json::to_vec(&(
                "zoen-member-role-review/1",
                &context.identity_id,
                &context.device_id,
                &context.space_id,
                &context.member_id,
                &context.revision,
                &role,
            ))
            .map_err(|_| CoreError::Storage {
                message: "could not review member role".into(),
            })?;
            Ok(MemberRoleOption {
                role,
                revision: format!("{:x}", Sha256::digest(bytes)),
            })
        })
        .collect()
}
