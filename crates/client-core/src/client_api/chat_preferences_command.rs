//! Inputs for the three flat chat-preference commands.
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "client-types", derive(ts_rs::TS))]
pub(super) struct ChatPrefsInput {
    pub(super) space_id: String,
    pub(super) pinned: bool,
    pub(super) archived: bool,
    pub(super) muted: bool,
    #[serde(default)]
    #[cfg_attr(feature = "client-types", ts(optional))]
    pub(super) preserve_mute: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "client-types", derive(ts_rs::TS))]
pub(super) struct ChatMuteInput {
    pub(super) space_id: String,
    pub(super) mode: crate::ChatMuteMode,
    pub(super) expected_muted_until_ms: Option<String>,
    pub(super) expected_identity_id: String,
    pub(super) expected_device_id: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "client-types", derive(ts_rs::TS))]
pub(super) struct ChatMutedInput {
    pub(super) space_id: String,
    pub(super) muted: bool,
    pub(super) expected_identity_id: String,
    pub(super) expected_device_id: String,
}
