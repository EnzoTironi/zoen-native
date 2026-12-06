//! Current subject commitments share the checkpoint's atomic rename. They are
//! hashes of native state/policy, not copies of documents, credentials or money.
#![deny(
    clippy::all,
    clippy::pedantic,
    clippy::perf,
    clippy::unwrap_used,
    clippy::expect_used
)]
use super::digest::{digest, hash};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const MAX_SUBJECTS: usize = 512;
const MAX_UPDATES: usize = 8;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SubjectUpdate {
    pub subject: String,
    pub previous: Option<String>,
    pub next: String,
}

pub(super) fn well_formed(updates: &[SubjectUpdate]) -> bool {
    let mut unique = BTreeSet::new();
    updates.len() <= MAX_UPDATES
        && updates.iter().all(|update| {
            digest(&update.subject)
                && digest(&update.next)
                && update.previous.as_ref().is_none_or(|value| digest(value))
                && update.previous.as_ref() != Some(&update.next)
                && unique.insert(&update.subject)
        })
}

pub(super) fn apply(
    subjects: &BTreeMap<String, String>,
    updates: &[SubjectUpdate],
) -> Option<BTreeMap<String, String>> {
    if !well_formed(updates) {
        return None;
    }
    let mut next = subjects.clone();
    for update in updates {
        if subjects.get(&update.subject) != update.previous.as_ref() {
            return None;
        }
        next.insert(update.subject.clone(), update.next.clone());
    }
    valid(&next).then_some(next)
}

pub(super) fn valid(subjects: &BTreeMap<String, String>) -> bool {
    subjects.len() <= MAX_SUBJECTS
        && subjects
            .iter()
            .all(|(subject, value)| digest(subject) && digest(value))
}

pub(super) fn commitment(subjects: &BTreeMap<String, String>) -> Option<String> {
    if subjects.is_empty() {
        None
    } else {
        hash(&("runtime-continuity/subjects/1", subjects))
    }
}
