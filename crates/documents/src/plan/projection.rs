use crate::{Attrs, Kind, Run};
use loro::{LoroText, TextDelta};
use serde::Serialize;

use super::{
    codec::{parse_prose_kind, validate_mark_value},
    error, parse_role, stable_id, BlockKind, Container, ContainerTrait, Digest, HashSet, LineView,
    LoroMap, LoroValue, Node, Page, PlanDocument, PlanLine, PlanView, Result, SectionView, Sha256,
    TotalCents, ValueOrContainer, SCHEMA,
};

pub(super) fn block_map(page: &Page, index: usize) -> Result<LoroMap> {
    match page.blocks_list().get(index) {
        Some(ValueOrContainer::Container(Container::Map(m))) => Ok(m),
        _ => Err(error("invalid block map")),
    }
}

pub(super) fn block_position(page: &Page, id: &str) -> Result<Option<usize>> {
    for i in 0..page.blocks_list().len() {
        if string(&block_map(page, i)?, "id")? == id {
            return Ok(Some(i));
        }
    }
    Ok(None)
}

pub(super) fn text_container(map: &LoroMap) -> Result<LoroText> {
    match map.get("text") {
        Some(ValueOrContainer::Container(Container::Text(t))) => Ok(t),
        _ => Err(error("invalid rich text container")),
    }
}

pub(super) fn string(map: &LoroMap, key: &str) -> Result<String> {
    match map.get(key) {
        Some(ValueOrContainer::Value(LoroValue::String(s))) => Ok(s.to_string()),
        _ => Err(error(format!("missing or invalid plan field {key}"))),
    }
}

pub(super) fn integer(map: &LoroMap, key: &str) -> Result<i64> {
    match map.get(key) {
        Some(ValueOrContainer::Value(LoroValue::I64(n))) => Ok(n),
        _ => Err(error(format!("missing or invalid integer {key}"))),
    }
}

pub(super) fn budget(map: &LoroMap) -> Result<Option<i64>> {
    match map.get("budget_cents") {
        Some(ValueOrContainer::Value(LoroValue::Null)) => Ok(None),
        Some(ValueOrContainer::Value(LoroValue::I64(n))) => Ok(Some(n)),
        _ => Err(error("missing or invalid budget")),
    }
}

pub(super) fn line(node: &Node) -> Result<PlanLine> {
    if node.kind != BlockKind::Line {
        return Err(error("not a plan line"));
    }
    let done = match node.map.get("done") {
        Some(ValueOrContainer::Value(LoroValue::Bool(v))) => v,
        _ => return Err(error("missing or invalid done")),
    };
    Ok(PlanLine {
        id: string(&node.map, "line_id")?,
        text: node.text.to_string(),
        cost_cents: integer(&node.map, "cost_cents")?,
        done,
    })
}

pub(super) fn read_nodes(page: &Page, root: &str) -> Result<Vec<Node>> {
    let meta = page.doc.get_map("page");
    if string(&meta, "schema")? != SCHEMA || string(&meta, "root")? != root {
        return Err(error("plan seed identity mismatch"));
    }
    if meta
        .keys()
        .any(|key| !matches!(key.as_str(), "schema" | "root"))
    {
        return Err(error("unknown plan root attribute"));
    }
    let list = page.blocks_list();
    let mut result = Vec::with_capacity(list.len());
    let mut ids = HashSet::new();
    let mut texts = HashSet::new();
    for i in 0..list.len() {
        let Some(ValueOrContainer::Container(Container::Map(map))) = list.get(i) else {
            return Err(error("plan blocks must be maps"));
        };
        let node = read_node(map)?;
        if !ids.insert(node.id.clone()) || !texts.insert(node.text.id()) {
            return Err(error("invalid or duplicate internal block ID"));
        }
        result.push(node);
    }
    if result.len() < 2
        || result[0].kind != BlockKind::Title
        || result[1].kind != BlockKind::Summary
        || result[0].id != stable_id(root, "title", "", 0)?
        || result[1].id != stable_id(root, "summary", "", 0)?
        || result[2..]
            .iter()
            .any(|n| matches!(n.kind, BlockKind::Title | BlockKind::Summary))
    {
        return Err(error(
            "plan title and summary anchors must remain unique and first",
        ));
    }
    Ok(result)
}

pub(super) fn role_key(kind: BlockKind, key: &str) -> bool {
    matches!(key, "id" | "kind" | "text")
        || match kind {
            BlockKind::Title => key == "budget_cents",
            BlockKind::Line => matches!(key, "line_id" | "cost_cents" | "done"),
            BlockKind::Prose => key == "prose_kind",
            BlockKind::Summary | BlockKind::Section => false,
        }
}

pub(super) fn read_node(map: LoroMap) -> Result<Node> {
    let id = string(&map, "id")?;
    if id.trim().is_empty() || id.len() > crate::MAX_BLOCK_ID_BYTES {
        return Err(error("invalid internal block ID"));
    }
    let kind = parse_role(&string(&map, "kind")?)?;
    if map.keys().any(|key| !role_key(kind, key.as_str())) {
        return Err(error("attribute does not belong to its plan block role"));
    }
    let text = text_container(&map)?;
    let node = Node {
        id,
        kind,
        map,
        text,
    };
    match kind {
        BlockKind::Title => {
            budget(&node.map)?;
        }
        BlockKind::Line => {
            line(&node)?;
        }
        BlockKind::Prose => {
            parse_prose_kind(&string(&node.map, "prose_kind")?)?;
        }
        BlockKind::Summary | BlockKind::Section => {}
    }
    read_runs(&node.text)?;
    Ok(node)
}

pub(super) fn line_hash(line: &PlanLine) -> Result<String> {
    let bytes = serde_json::to_vec(&(&line.text, line.cost_cents)).map_err(error)?;
    Ok(hex::encode(Sha256::digest(bytes)))
}

pub(super) fn project(page: &Page, root: &str) -> Result<PlanView> {
    let nodes = read_nodes(page, root)?;
    let mut sections: Vec<SectionView> = Vec::new();
    let mut sum = Some(0_i128);
    for node in &nodes[2..] {
        match node.kind {
            BlockKind::Section => sections.push(SectionView {
                block_id: Some(node.id.clone()),
                title: node.text.to_string(),
                recovered: false,
                lines: Vec::new(),
            }),
            BlockKind::Line => {
                if sections.is_empty() {
                    sections.push(SectionView {
                        block_id: None,
                        title: "Recovered lines".into(),
                        recovered: true,
                        lines: Vec::new(),
                    });
                }
                let line = line(node)?;
                sum = sum.and_then(|n| n.checked_add(i128::from(line.cost_cents)));
                let content_hash = line_hash(&line)?;
                sections
                    .last_mut()
                    .ok_or_else(|| error("line section missing"))?
                    .lines
                    .push(LineView {
                        block_id: node.id.clone(),
                        line,
                        content_hash,
                    });
            }
            BlockKind::Prose => {}
            _ => return Err(error("unexpected anchor inside plan body")),
        }
    }
    let total = sum
        .and_then(|n| i64::try_from(n).ok())
        .map_or(TotalCents::Overflow, TotalCents::Cents);
    Ok(PlanView {
        title: nodes[0].text.to_string(),
        summary: nodes[1].text.to_string(),
        budget_cents: budget(&nodes[0].map)?,
        sections,
        total,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanBlock {
    pub id: String,
    pub content: PlanBlockContent,
    pub runs: Vec<Run>,
}

impl PlanBlock {
    pub fn plain_text(&self) -> String {
        self.runs.iter().map(|run| run.text.as_str()).collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum PlanBlockContent {
    Title {
        budget_cents: Option<i64>,
    },
    Summary,
    Section,
    Line {
        legacy_id: String,
        cost_cents: i64,
        done: bool,
    },
    Prose {
        kind: Kind,
    },
}

impl PlanBlockContent {
    pub(super) fn role(&self) -> BlockKind {
        match self {
            Self::Title { .. } => BlockKind::Title,
            Self::Summary => BlockKind::Summary,
            Self::Section => BlockKind::Section,
            Self::Line { .. } => BlockKind::Line,
            Self::Prose { .. } => BlockKind::Prose,
        }
    }
}

impl PlanDocument {
    pub fn blocks(&self) -> Result<Vec<PlanBlock>> {
        read_nodes(&self.page, self.seed.root())?
            .iter()
            .map(project_block)
            .collect()
    }

    /// Exact typed block content and canonical supported marks. Financial approval keeps
    /// its separate text/cents-only hash through ExpectedLine.
    pub fn semantic_hash(&self) -> Result<String> {
        let mut hash = Sha256::new().chain_update(b"zoen-plan-semantic-v1\0");
        for block in self.blocks()? {
            let bytes = serde_json::to_vec(&(
                &block.id,
                &block.content,
                block.plain_text(),
                crate::canonical_spans(&block.runs),
            ))
            .map_err(error)?;
            hash.update((bytes.len() as u64).to_le_bytes());
            hash.update(bytes);
        }
        Ok(hex::encode(hash.finalize()))
    }
}

fn project_block(node: &Node) -> Result<PlanBlock> {
    let content = match node.kind {
        BlockKind::Title => PlanBlockContent::Title {
            budget_cents: budget(&node.map)?,
        },
        BlockKind::Summary => PlanBlockContent::Summary,
        BlockKind::Section => PlanBlockContent::Section,
        BlockKind::Line => {
            let value = line(node)?;
            PlanBlockContent::Line {
                legacy_id: value.id,
                cost_cents: value.cost_cents,
                done: value.done,
            }
        }
        BlockKind::Prose => PlanBlockContent::Prose {
            kind: parse_prose_kind(&string(&node.map, "prose_kind")?)?,
        },
    };
    Ok(PlanBlock {
        id: node.id.clone(),
        content,
        runs: read_runs(&node.text)?,
    })
}

pub(super) fn read_runs(text: &LoroText) -> Result<Vec<Run>> {
    let mut runs: Vec<Run> = Vec::new();
    for delta in text.to_delta() {
        let TextDelta::Insert { insert, attributes } = delta else {
            return Err(error("unsupported plan text delta"));
        };
        let mut attrs = Attrs::default();
        for (key, value) in attributes.unwrap_or_default() {
            validate_mark_value(&key, &value)?;
            let on = matches!(value, LoroValue::Bool(true));
            match key.as_str() {
                "b" => attrs.bold = on,
                "i" => attrs.italic = on,
                "s" => attrs.strike = on,
                "c" => attrs.code = on,
                "hb" => attrs.hard_break = on,
                "a" => {
                    if let LoroValue::String(url) = value {
                        attrs.link = Some(url.to_string());
                    }
                }
                _ => return Err(error("unsupported plan mark")),
            }
        }
        if insert.is_empty() {
            continue;
        }
        if let Some(previous) = runs.last_mut().filter(|run| run.attrs == attrs) {
            previous.text.push_str(&insert);
        } else {
            runs.push(Run {
                text: insert,
                attrs,
            });
        }
    }
    Ok(runs)
}
