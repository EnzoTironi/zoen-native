//! Writes the Loro registers shared by deterministic legacy replay, commands and observed edits.

use super::{
    budget, error, integer, BlockKind, LoroMap, LoroText, LoroValue, PlanLine, Result,
    ValueOrContainer,
};

pub(super) fn initialize_block(
    map: &LoroMap,
    id: &str,
    kind: BlockKind,
    text: &str,
    line: Option<&PlanLine>,
    budget: Option<i64>,
) -> Result<()> {
    map.insert("id", id).map_err(error)?;
    map.insert("kind", kind.id()).map_err(error)?;
    let rich = map
        .insert_container("text", LoroText::new())
        .map_err(error)?;
    if !text.is_empty() {
        rich.insert(0, text).map_err(error)?;
    }
    if kind == BlockKind::Title {
        map.insert(
            "budget_cents",
            budget.map_or(LoroValue::Null, LoroValue::I64),
        )
        .map_err(error)?;
    }
    if let Some(line) = line {
        map.insert("line_id", line.id.as_str()).map_err(error)?;
        map.insert("cost_cents", line.cost_cents).map_err(error)?;
        map.insert("done", line.done).map_err(error)?;
    }
    Ok(())
}

pub(super) fn set_budget(map: &LoroMap, value: Option<i64>) -> Result<()> {
    if budget(map)? != value {
        map.insert(
            "budget_cents",
            value.map_or(LoroValue::Null, LoroValue::I64),
        )
        .map_err(error)?;
    }
    Ok(())
}

// Deterministic scalar-index edit, preserving source bytes including CRLF/U+2028.
pub(super) fn set_text(text: &LoroText, target: &str) -> Result<()> {
    let before: Vec<_> = text.to_string().chars().collect();
    let after: Vec<_> = target.chars().collect();
    let prefix = before
        .iter()
        .zip(&after)
        .take_while(|(a, b)| a == b)
        .count();
    let suffix = before[prefix..]
        .iter()
        .rev()
        .zip(after[prefix..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let remove = before.len() - prefix - suffix;
    if remove > 0 {
        text.delete(prefix, remove).map_err(error)?;
    }
    let add: String = after[prefix..after.len() - suffix].iter().collect();
    if !add.is_empty() {
        text.insert(prefix, &add).map_err(error)?;
    }
    Ok(())
}

pub(super) fn set_line_fields(
    map: &LoroMap,
    cost_cents: Option<i64>,
    done: Option<bool>,
) -> Result<()> {
    if let Some(cost_cents) = cost_cents {
        if integer(map, "cost_cents")? != cost_cents {
            map.insert("cost_cents", cost_cents).map_err(error)?;
        }
    }
    if let Some(done) = done {
        if !matches!(map.get("done"), Some(ValueOrContainer::Value(LoroValue::Bool(before))) if before == done)
        {
            map.insert("done", done).map_err(error)?;
        }
    }
    Ok(())
}
