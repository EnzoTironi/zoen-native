//! Admission of raw operations and staged maps against retained Plan history.
use super::{
    codec, editor_fork, error, parse_role, read_node, read_nodes, role_key, string, BlockKind,
    CanonicalPlanSeed, Page, PlanDocument, PlanError, PlanUpdate, Result, VersionVector,
    MIGRATION_PEER,
};
use loro::{
    ContainerID, ContainerType, JsonMapOp, JsonMovableListOp, JsonOpContent, LoroValue, ID,
};
use std::collections::{HashMap, HashSet};

impl PlanDocument {
    pub(super) fn import_staged(
        &self,
        update: &PlanUpdate,
        seed: &CanonicalPlanSeed,
    ) -> Result<Page> {
        codec::validate(&self.page, update, seed)?;
        validate_identity_operations(&self.page, update)?;
        validate_operations(&self.page, update)?;
        let staged = editor_fork(&self.page)?;
        let status = staged
            .doc
            .import_json_updates(update.0.clone())
            .map_err(error)?;
        if status.pending.is_some_and(|p| !p.is_empty())
            || update
                .0
                .start_version
                .iter()
                .any(|id| !staged.version().includes_id(id))
        {
            return Err(PlanError::MissingDependencies);
        }
        read_nodes(&staged, seed.root())?;
        validate_touched_maps(&staged, update)?;
        Ok(staged)
    }
}

fn immutable_key(key: &str) -> bool {
    matches!(key, "id" | "kind" | "line_id" | "text" | "schema" | "root")
}

// Covered operations have already passed exact collision validation. Inspect new identity
// writes against retained map state, including blocks removed from the visible list, so
// validation does not export the document's entire history on every bounded packet.
fn validate_identity_operations(page: &Page, update: &PlanUpdate) -> Result<()> {
    let mut known = HashMap::new();
    let vv = page.version();
    for change in &update.0.changes {
        for op in &change.ops {
            let JsonOpContent::Map(map) = &op.content else {
                continue;
            };
            let key = match map {
                JsonMapOp::Insert { key, .. } | JsonMapOp::Delete { key } => key,
            };
            if !immutable_key(key) {
                continue;
            }
            if op.counter < *vv.get(&change.id.peer).unwrap_or(&0) {
                continue;
            }
            let address = (op.container.clone(), key.clone());
            let witness = (
                change.id.peer,
                op.counter,
                serde_json::to_value(op).map_err(error)?,
            );
            if let Some(prior) = known.get(&address) {
                if prior != &witness {
                    return Err(error("immutable plan metadata changed"));
                }
            } else {
                if matches!(map, JsonMapOp::Delete { .. }) {
                    return Err(error("immutable plan metadata deleted"));
                }
                if page
                    .doc
                    .try_get_map(op.container.clone())
                    .is_some_and(|m| m.get(key).is_some())
                {
                    return Err(error("immutable plan metadata changed"));
                }
                known.insert(address, witness);
            }
        }
    }
    Ok(())
}

// Lifetime history is bounded explicitly here. Deleted IDs are never removed from this
// registry or reused by a new ordinary block. No second persistent store is introduced.
pub(super) fn historical_ids(page: &Page) -> Result<HashMap<String, HashSet<ContainerID>>> {
    let update =
        PlanUpdate(page.doc.export_json_updates_without_peer_compression(
            &VersionVector::default(),
            &page.version(),
        ));
    codec::fingerprint(&update)?;
    let mut result: HashMap<String, HashSet<ContainerID>> = HashMap::new();
    for change in update.0.changes {
        for op in change.ops {
            if let JsonOpContent::Map(JsonMapOp::Insert {
                key,
                value: LoroValue::String(id),
            }) = op.content
            {
                if key == "id" {
                    result
                        .entry(id.to_string())
                        .or_default()
                        .insert(op.container);
                }
            }
        }
    }
    Ok(result)
}

pub(super) fn unused_id(page: &Page) -> Result<String> {
    let history = historical_ids(page)?;
    loop {
        let mut bytes = [0; 16];
        getrandom::getrandom(&mut bytes).map_err(error)?;
        let id = hex::encode(bytes);
        if !history.contains_key(&id) {
            return Ok(id);
        }
    }
}

fn validate_operations(page: &Page, update: &PlanUpdate) -> Result<()> {
    let vv = page.version();
    let mut ids = historical_ids(page)?;
    let mut roles = HashMap::new();
    for change in &update.0.changes {
        for op in &change.ops {
            if let JsonOpContent::Map(JsonMapOp::Insert {
                key,
                value: LoroValue::String(role),
            }) = &op.content
            {
                if key == "kind" {
                    roles.insert(op.container.clone(), parse_role(role)?);
                }
                if key == "id" && change.id.peer == MIGRATION_PEER {
                    ids.entry(role.to_string())
                        .or_default()
                        .insert(op.container.clone());
                }
            }
        }
    }
    for change in &update.0.changes {
        for op in &change.ops {
            if op.counter < *vv.get(&change.id.peer).unwrap_or(&0) {
                continue;
            }
            match &op.content {
                JsonOpContent::Map(JsonMapOp::Insert { key, value }) => {
                    if matches!(&op.container, ContainerID::Root { name, .. } if name.as_str() == "page")
                    {
                        if !matches!(key.as_str(), "schema" | "root") {
                            return Err(error("unknown plan root attribute"));
                        }
                        continue;
                    }
                    let role = page
                        .doc
                        .try_get_map(op.container.clone())
                        .and_then(|map| string(&map, "kind").ok())
                        .map(|role| parse_role(&role))
                        .transpose()?
                        .or_else(|| roles.get(&op.container).copied())
                        .ok_or_else(|| error("plan attributes need a typed block role"))?;
                    if !role_key(role, key) {
                        return Err(error("attribute does not belong to its plan block role"));
                    }
                    if change.id.peer != MIGRATION_PEER {
                        if key == "id" {
                            let LoroValue::String(id) = value else {
                                return Err(error("invalid block ID"));
                            };
                            let owners = ids.entry(id.to_string()).or_default();
                            if owners.iter().any(|owner| *owner != op.container) {
                                return Err(error("a historical plan block ID cannot be reused"));
                            }
                            owners.insert(op.container.clone());
                        }
                        if key == "text" {
                            let expected = ContainerID::new_normal(
                                ID::new(change.id.peer, op.counter),
                                ContainerType::Text,
                            );
                            if value != &LoroValue::Container(expected) {
                                return Err(error("a new block must own its rich text container"));
                            }
                        }
                    }
                }
                JsonOpContent::MovableList(JsonMovableListOp::Insert { value, .. }) => {
                    if change.id.peer != MIGRATION_PEER {
                        for (offset, value) in value.iter().enumerate() {
                            let expected = ContainerID::new_normal(
                                ID::new(change.id.peer, op.counter + offset as i32),
                                ContainerType::Map,
                            );
                            if value != &LoroValue::Container(expected) {
                                return Err(error("a new list entry must own a new block map"));
                            }
                        }
                    }
                }
                JsonOpContent::MovableList(JsonMovableListOp::Set { value, .. })
                    if change.id.peer != MIGRATION_PEER =>
                {
                    let expected = ContainerID::new_normal(
                        ID::new(change.id.peer, op.counter),
                        ContainerType::Map,
                    );
                    if value != &LoroValue::Container(expected) {
                        return Err(error("a replacement list entry must own a new block map"));
                    }
                }
                _ => {}
            }
        }
    }
    Ok(())
}

fn validate_touched_maps(page: &Page, update: &PlanUpdate) -> Result<()> {
    let mut maps = HashSet::new();
    for change in &update.0.changes {
        for op in &change.ops {
            if op.container.container_type() == ContainerType::Map
                && matches!(op.container, ContainerID::Normal { .. })
            {
                maps.insert(op.container.clone());
            }
        }
    }
    for address in maps {
        let map = page
            .doc
            .try_get_map(address)
            .ok_or_else(|| error("missing typed block map"))?;
        let node = read_node(map)?;
        if node.kind == BlockKind::Line
            && node.map.get_last_editor("line_id") != Some(MIGRATION_PEER)
            && string(&node.map, "line_id")? != format!("ln_{}", node.id)
        {
            return Err(error("new line identity must derive from its block ID"));
        }
    }
    Ok(())
}
