//! Apply typed edits against a verified observed Plan branch.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::*;
use super::{admission::historical_ids, codec::parse_prose_kind, projection::read_runs};
use crate::{BlockEdit, Kind, Span};

#[derive(Clone, Debug)]
pub struct PlanBlockEdit {
    pub id: String,
    pub content: PlanBlockContent,
    pub text: String,
    /// UTF-16 scalar boundaries into the exact raw text, using Page's supported marks.
    pub spans: Vec<Span>,
}

/// A locally verified causal revision. It includes operation witnesses rather than just a
/// visible-content hash, so deleted or overwritten historical operations remain bound.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanRevision {
    root: String,
    frontiers: Frontiers,
    version: PlanVersion,
    operations: [u8; 32],
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RevisionToken {
    schema: String,
    root: String,
    frontiers_hex: String,
    operations_hex: String,
}

impl PlanRevision {
    /// A bounded witness, not an authority or a serialized caller-supplied document.
    pub const MAX_ENCODED_BYTES: usize = 64 * 1024;

    pub fn encode(&self) -> Result<Vec<u8>> {
        let token = RevisionToken {
            schema: "zoen.plan.revision.v1".into(),
            root: self.root.clone(),
            frontiers_hex: hex::encode(self.frontiers.encode()),
            operations_hex: hex::encode(self.operations),
        };
        // Check the large variable field before the serializer allocates its output.
        if token.frontiers_hex.len() > Self::MAX_ENCODED_BYTES {
            return Err(PlanError::Limit("plan revision token"));
        }
        let bytes = codec::bounded_json(&token)?;
        if bytes.len() > Self::MAX_ENCODED_BYTES {
            return Err(PlanError::Limit("plan revision token"));
        }
        Ok(bytes)
    }
}

impl PlanDocument {
    pub fn verify_revision(&self, encoded: &[u8]) -> Result<PlanRevision> {
        if encoded.len() > PlanRevision::MAX_ENCODED_BYTES {
            return Err(PlanError::Limit("plan revision token"));
        }
        let token: RevisionToken =
            serde_json::from_value(codec::strict_value(encoded)?).map_err(error)?;
        if token.schema != "zoen.plan.revision.v1" || token.root != self.seed.root() {
            return Err(PlanError::InvalidRevision);
        }
        let frontiers_bytes = hex::decode(&token.frontiers_hex).map_err(error)?;
        let frontiers = Frontiers::decode(&frontiers_bytes).map_err(error)?;
        let operations_bytes = hex::decode(&token.operations_hex).map_err(error)?;
        let operations: [u8; 32] = operations_bytes
            .try_into()
            .map_err(|_| PlanError::InvalidRevision)?;
        if hex::encode(&frontiers_bytes) != token.frontiers_hex
            || frontiers.encode() != frontiers_bytes
            || hex::encode(operations) != token.operations_hex
        {
            return Err(PlanError::InvalidRevision);
        }
        let version = self
            .page
            .doc
            .frontiers_to_vv(&frontiers)
            .ok_or(PlanError::InvalidRevision)?;
        let revision = PlanRevision {
            root: token.root,
            frontiers,
            version: PlanVersion(version),
            operations,
        };
        self.at(&revision)?;
        Ok(revision)
    }

    pub fn revision(&self) -> Result<PlanRevision> {
        self.blocks()?;
        Ok(PlanRevision {
            root: self.seed.root().into(),
            frontiers: self.page.frontiers(),
            version: self.version(),
            operations: codec::fingerprint(&self.full_update())?,
        })
    }

    pub fn at(&self, revision: &PlanRevision) -> Result<Self> {
        if revision.root != self.seed.root()
            || !self.page.version().includes_vv(&revision.version.0)
            || self.page.doc.frontiers_to_vv(&revision.frontiers).as_ref()
                != Some(&revision.version.0)
        {
            return Err(PlanError::InvalidRevision);
        }
        let historical = self.page.at(&revision.frontiers).map_err(error)?;
        let result = Self {
            page: editor_fork(&historical)?,
            seed: self.seed.clone(),
        };
        if codec::fingerprint(&result.full_update())? != revision.operations {
            return Err(PlanError::InvalidRevision);
        }
        result.blocks()?;
        Ok(result)
    }

    /// Edits an independent observed branch, then atomically admits its delta into the
    /// current document. Unseen blocks and untouched independent registers are retained.
    pub fn apply_from(
        &mut self,
        revision: &PlanRevision,
        order: &[String],
        changed: &[PlanBlockEdit],
    ) -> Result<CommandResult> {
        let observed = self.at(revision)?;
        validate_edit(&self.page, &observed, order, changed)?;
        let before = observed.version();
        apply_edit(&observed.page, order, changed)?;
        observed.page.doc.commit();
        read_nodes(&observed.page, self.seed.root())?;
        if observed.version() == before {
            return Ok(CommandResult::Unchanged);
        }
        let update = observed.updates_since(&before)?;
        let staged = self.import_staged(&update, &self.seed)?;
        self.page = staged;
        Ok(CommandResult::Changed)
    }
}

fn validate_edit(
    current: &Page,
    observed: &PlanDocument,
    order: &[String],
    changed: &[PlanBlockEdit],
) -> Result<()> {
    let blocks = observed.blocks()?;
    let existing: HashMap<_, _> = blocks
        .iter()
        .map(|block| (block.id.as_str(), block))
        .collect();
    let ordered = crate::validate_ids(order).map_err(error)?;
    if order.len() < 2 || order[0] != blocks[0].id || order[1] != blocks[1].id {
        return Err(error("plan anchors must remain unique and first"));
    }
    let historical = historical_ids(current)?;
    let mut edited = HashSet::new();
    let mut bytes = order
        .iter()
        .try_fold(0usize, |sum, id| sum.checked_add(id.len()))
        .ok_or(PlanError::Limit("plan edit bytes"))?;
    for edit in changed {
        if !ordered.contains(edit.id.as_str()) || !edited.insert(edit.id.as_str()) {
            return Err(error("changed block must occur once in the order"));
        }
        if edit.text.chars().count() > MAX_PLAN_ATOMS
            || edit.spans.len() > crate::MAX_SPANS_PER_BLOCK
        {
            return Err(PlanError::Limit("plan edit characters or spans"));
        }
        let attributes = match &edit.content {
            PlanBlockContent::Line { legacy_id, .. } => legacy_id.len(),
            PlanBlockContent::Prose { kind } => {
                let strings = match kind {
                    Kind::Code { lang } => lang.len(),
                    Kind::Image { url, alt, title } => url
                        .len()
                        .checked_add(alt.len())
                        .and_then(|n| n.checked_add(title.len()))
                        .ok_or(PlanError::Limit("plan prose kind"))?,
                    _ => 0,
                };
                if strings > crate::MAX_SPAN_VALUE_BYTES {
                    return Err(PlanError::Limit("plan prose kind"));
                }
                strings
            }
            _ => 0,
        };
        if attributes > MAX_PLAN_PACKET_BYTES {
            return Err(PlanError::Limit("plan edit bytes"));
        }
        for span in &edit.spans {
            bytes = bytes
                .checked_add(span.key.len())
                .and_then(|n| n.checked_add(span.value.len()))
                .and_then(|n| n.checked_add(32))
                .filter(|n| *n <= MAX_PLAN_PACKET_BYTES)
                .ok_or(PlanError::Limit("plan edit bytes"))?;
        }
        bytes = bytes
            .checked_add(edit.text.len())
            .and_then(|n| {
                codec::bounded_json(&edit.content)
                    .ok()
                    .and_then(|content| n.checked_add(content.len()))
            })
            .filter(|n| *n <= MAX_PLAN_PACKET_BYTES)
            .ok_or(PlanError::Limit("plan edit bytes"))?;
        validate_spans(edit)?;
        let old = existing.get(edit.id.as_str()).copied();
        validate_content(&edit.id, &edit.content, old.map(|block| &block.content))?;
        if old.is_none() && historical.contains_key(&edit.id) {
            return Err(error("a historical plan block ID cannot be reused"));
        }
    }
    if bytes > MAX_PLAN_PACKET_BYTES || order.len() > MAX_PLAN_ATOMS {
        return Err(PlanError::Limit("plan edit size"));
    }
    if order
        .iter()
        .any(|id| !existing.contains_key(id.as_str()) && !edited.contains(id.as_str()))
    {
        return Err(error("new plan block requires typed content"));
    }
    Ok(())
}

fn validate_content(
    id: &str,
    target: &PlanBlockContent,
    old: Option<&PlanBlockContent>,
) -> Result<()> {
    if old.is_some_and(|old| old.role() != target.role())
        || (old.is_none()
            && matches!(
                target,
                PlanBlockContent::Title { .. } | PlanBlockContent::Summary
            ))
    {
        return Err(error("plan block roles are immutable"));
    }
    match target {
        PlanBlockContent::Title { budget_cents } => {
            if budget_cents.is_some_and(|cents| cents < 0) && old != Some(target) {
                return Err(error("new budget cannot be negative"));
            }
        }
        PlanBlockContent::Line {
            legacy_id,
            cost_cents,
            ..
        } => {
            let previous = match old {
                Some(PlanBlockContent::Line {
                    legacy_id: prior_id,
                    cost_cents,
                    ..
                }) => {
                    if prior_id != legacy_id {
                        return Err(error("legacy line identity is immutable"));
                    }
                    Some(*cost_cents)
                }
                None => {
                    if *legacy_id != format!("ln_{id}") {
                        return Err(error("new line identity must derive from its block ID"));
                    }
                    None
                }
                _ => return Err(error("plan block roles are immutable")),
            };
            if *cost_cents < 0 && previous != Some(*cost_cents) {
                return Err(error("new cost cannot be negative"));
            }
        }
        PlanBlockContent::Prose { kind } => {
            parse_prose_kind(&serde_json::to_string(kind).map_err(error)?)?;
        }
        PlanBlockContent::Summary | PlanBlockContent::Section => {}
    }
    Ok(())
}

fn validate_spans(edit: &PlanBlockEdit) -> Result<Vec<Span>> {
    crate::validate_spans(&BlockEdit {
        id: edit.id.clone(),
        kind: Kind::Paragraph,
        text: edit.text.clone(),
        spans: edit.spans.clone(),
    })
    .map_err(error)?;
    let mut ranges: HashMap<&str, Vec<Span>> = HashMap::new();
    for span in &edit.spans {
        if span.key != "a" && !matches!(span.value.as_str(), "" | "1") {
            return Err(error("boolean plan marks require an empty value or one"));
        }
        if span.start < span.end {
            let mut normalized = span.clone();
            if normalized.key != "a" {
                normalized.value.clear();
            }
            ranges.entry(&span.key).or_default().push(normalized);
        }
    }
    let mut merged: Vec<Span> = Vec::new();
    for group in ranges.values_mut() {
        group.sort_by_key(|span| (span.start, span.end));
        for span in group.iter() {
            if let Some(prior) = merged.last_mut().filter(|prior| prior.key == span.key) {
                if span.start < prior.end && span.value != prior.value {
                    return Err(error("conflicting overlapping plan marks"));
                }
                if span.start <= prior.end && span.value == prior.value {
                    prior.end = prior.end.max(span.end);
                    continue;
                }
            }
            merged.push(span.clone());
        }
    }
    Ok(merged)
}

fn apply_edit(page: &Page, order: &[String], changed: &[PlanBlockEdit]) -> Result<()> {
    let list = page.blocks_list();
    let desired: HashSet<_> = order.iter().map(String::as_str).collect();
    for index in (0..list.len()).rev() {
        if !desired.contains(string(&block_map(page, index)?, "id")?.as_str()) {
            list.delete(index, 1).map_err(error)?;
        }
    }
    let edits: HashMap<_, _> = changed
        .iter()
        .map(|edit| (edit.id.as_str(), edit))
        .collect();
    for (index, id) in order.iter().enumerate() {
        let map = if let Some(position) = block_position(page, id)? {
            if position != index {
                list.mov(position, index).map_err(error)?;
            }
            block_map(page, index)?
        } else {
            let edit = edits
                .get(id.as_str())
                .ok_or_else(|| error("missing new block edit"))?;
            let map = list
                .insert_container(index, LoroMap::new())
                .map_err(error)?;
            let legacy = match &edit.content {
                PlanBlockContent::Line {
                    legacy_id,
                    cost_cents,
                    done,
                } => Some(PlanLine {
                    id: legacy_id.clone(),
                    text: edit.text.clone(),
                    cost_cents: *cost_cents,
                    done: *done,
                }),
                _ => None,
            };
            initialize_block(
                &map,
                id,
                edit.content.role(),
                &edit.text,
                legacy.as_ref(),
                None,
            )?;
            if let PlanBlockContent::Prose { kind } = &edit.content {
                map.insert("prose_kind", serde_json::to_string(kind).map_err(error)?)
                    .map_err(error)?;
            }
            map
        };
        if let Some(edit) = edits.get(id.as_str()) {
            apply_fields(&map, &edit.content)?;
            apply_rich_text(&text_container(&map)?, edit)?;
        }
    }
    Ok(())
}

fn apply_fields(map: &LoroMap, content: &PlanBlockContent) -> Result<()> {
    match content {
        PlanBlockContent::Title { budget_cents } => set_budget(map, *budget_cents)?,
        PlanBlockContent::Line {
            cost_cents, done, ..
        } => {
            if integer(map, "cost_cents")? != *cost_cents {
                map.insert("cost_cents", *cost_cents).map_err(error)?;
            }
            if !matches!(map.get("done"), Some(ValueOrContainer::Value(LoroValue::Bool(before))) if before == *done)
            {
                map.insert("done", *done).map_err(error)?;
            }
        }
        PlanBlockContent::Prose { kind } => {
            let encoded = serde_json::to_string(kind).map_err(error)?;
            if string(map, "prose_kind")? != encoded {
                map.insert("prose_kind", encoded).map_err(error)?;
            }
        }
        PlanBlockContent::Summary | PlanBlockContent::Section => {}
    }
    Ok(())
}

fn apply_rich_text(text: &LoroText, edit: &PlanBlockEdit) -> Result<()> {
    if text.to_string() != edit.text {
        text.update(&edit.text, Default::default()).map_err(error)?;
    }
    let have = crate::char_marks(&read_runs(text)?);
    let length = edit.text.chars().count();
    let mut want: HashMap<_, _> = crate::MARKS
        .into_iter()
        .map(|(key, _)| (key, vec![None; length]))
        .collect();
    for span in validate_spans(edit)? {
        let start = crate::u16_to_char(&edit.text, span.start as usize);
        let end = crate::u16_to_char(&edit.text, span.end as usize);
        let value = if span.key == "a" {
            span.value.clone()
        } else {
            "1".into()
        };
        let slots = want
            .get_mut(span.key.as_str())
            .ok_or_else(|| error("unknown plan mark"))?;
        for slot in &mut slots[start..end] {
            *slot = Some(value.clone());
        }
    }
    for (key, _) in crate::MARKS {
        let mut index = 0;
        while index < length {
            if have[key][index] == want[key][index] {
                index += 1;
                continue;
            }
            let start = index;
            let target = &want[key][index];
            while index < length
                && have[key][index] != want[key][index]
                && &want[key][index] == target
            {
                index += 1;
            }
            match target {
                None => text.unmark(start..index, key).map_err(error)?,
                Some(value) => {
                    let value = if key == "a" {
                        LoroValue::from(value.as_str())
                    } else {
                        LoroValue::Bool(true)
                    };
                    text.mark(start..index, key, value).map_err(error)?;
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
