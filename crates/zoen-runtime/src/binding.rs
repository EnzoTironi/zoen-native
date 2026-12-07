//! Immutable attempt and price snapshot retained by admission, settlement and recovery.
use crate::{hash, pricing::BoundPrice, RuntimeError};
use serde::{Deserialize, Serialize};
use zoen_models::AttemptContext;

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Binding {
    pub(super) context: AttemptContext,
    pub(super) device_cert: String,
    pub(super) frontier: String,
    pub(super) period_start: i64,
    pub(super) policy_digest: String,
    pub(super) request_digest: String,
    pub(super) requested_output_tokens: u64,
    pub(super) hold_units: i64,
    pub(super) price: BoundPrice,
}
impl Binding {
    pub(super) fn digest(&self) -> Result<String, RuntimeError> {
        Ok(hash(
            &serde_json::to_vec(self).map_err(|_| RuntimeError::InvalidBinding)?,
        ))
    }
}
