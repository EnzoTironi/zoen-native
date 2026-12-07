use std::collections::HashMap;

use event_log::content_hash;
use grants::{standing_allow_permitted, standing_key};
use sha2::{Digest, Sha256};
use types::{
    new_id, ActionClass, AgentRequest, Capability, Event, EventBody, Grant, GrantScope, Identity,
    IdentityId, IdentityKind, ItemContent, ItemKind, ItemProposal, PageContent, PageManifest,
    PlanDoc, RequestResolution, Role, ToolDecision, TrustLevel,
};

use crate::dto::{ApproveOutcome, DecisionKind, PlanOutcome};
use crate::engine::{
    Engine, Entry, EntryBody, GrantState, ItemState, ReqStatus, RequestState, State, Version,
};
use crate::i18n::t;
use crate::pages::{BeforeEvent, Currentness, PlanRead, Projection};
use crate::{tr, CoreError};

type R<T> = Result<T, CoreError>;

impl Entry {
    pub(crate) fn reviewed_tool_message(&self, serving: &str) -> Option<(&str, String)> {
        let EntryBody::Message {
            text,
            attaches,
            reply,
            marks,
        } = &self.body
        else {
            return None;
        };
        if self.author != serving || marks.deleted || text.trim().is_empty() {
            return None;
        }
        let bytes = serde_json::to_vec(&(self.id(), &self.author, text, attaches, reply)).ok()?;
        Some((text, hex::encode(Sha256::digest(bytes))))
    }
}

impl State {
    pub(crate) fn tool_source_hashes(
        &self,
        space: &str,
        source: &str,
        serving: &str,
    ) -> Option<(String, String)> {
        let entry = self
            .spaces
            .get(space)?
            .entries
            .iter()
            .find(|entry| entry.id() == source)?;
        let (text, source_hash) = entry.reviewed_tool_message(serving)?;
        Some((source_hash, hex::encode(Sha256::digest(text.as_bytes()))))
    }
}

fn content_matches(kind: ItemKind, content: &ItemContent) -> bool {
    matches!(
        (kind, content),
        (ItemKind::Plan, ItemContent::Plan(_))
            | (ItemKind::Task | ItemKind::Note, ItemContent::Text { .. })
            | (ItemKind::App, ItemContent::App(_))
            | (ItemKind::Page, ItemContent::Page(_))
            | (ItemKind::File, ItemContent::File(_))
    )
}

impl ItemState {
    pub(crate) fn voice_edit_allowed(&self, author: &str, content: Option<&ItemContent>) -> bool {
        // Keep ownership after a rename or MIME change hides the voice tag, and when
        // an ordinary file is being turned into a voice note.
        !self
            .versions
            .iter()
            .map(|v| &v.content)
            .chain(content)
            .any(|c| matches!(c, ItemContent::File(f) if f.is_voice()))
            || self.versions.initial().author == author
    }
}

#[cfg(test)]
mod tests;

mod currentness;
mod decisions;
mod projection;
pub(crate) mod tool_review;
