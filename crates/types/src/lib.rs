//! # types
//!
//! Os **cinco primitivos** do domínio e o substrato de eventos.
//!
//! | Primitivo   | Aqui                                   |
//! |-------------|----------------------------------------|
//! | Identidade  | [`Identity`] (pessoa, agente ou Espaço) |
//! | Espaço      | [`EventBody::SpaceCreated`] + projeção  |
//! | Membro      | [`EventBody::MemberAdded`] / [`Role`]   |
//! | Item        | [`ItemContent`] versionado por eventos  |
//! | Concessão   | [`Grant`] / [`Capability`]              |
//!
//! Tudo que acontece num Espaço vira um [`Event`] assinado no log daquele Espaço
//! (ver `event-log`). Nenhuma tela mostra o log; ele é a fonte da verdade.

pub mod agent_behavior;
pub mod call_transport;
pub mod calls;
pub mod forwarding;
pub mod media;
pub use media::{
    AttachmentGrouping, AttachmentPresentation, AttachmentSendOptions, MediaGroup,
    MediaMetadataError, MessageMedia,
};
pub mod annotation;
pub mod owner_budget;
pub mod owner_policy_context;
pub use annotation::Annotation;
pub mod reply;
pub use reply::{ArtifactRequest, QuoteSpan, ReplyRef, SelectedQuote, SharedReply};
mod app_share;
pub use app_share::{AppCurrentShare, AppItemOrigin, AppShareRef};

mod ids;
pub use ids::{
    id_time_ms, new_id, new_secret_id, new_ulid, GrantId, IdError, IdentityId, ItemId, RequestId,
    SpaceId,
};
mod identity;
pub use identity::{AgentOwnerProof, Identity, IdentityKind, Privacy, Role, SpaceKind};
mod items;
pub use items::{
    AppDoc, ChunkRef, FileDoc, ItemContent, ItemKind, PageContent, PageManifest, PlanDoc, PlanLine,
    PlanManifestV1, PlanSection, VoiceMeta,
};
mod authority;
pub use authority::{
    canonical_json, ActionClass, AgentRequest, Capability, ConsentMode, Grant, GrantScope,
    ItemProposal, RequestResolution, ToolDecision, ToolProposal, ToolReviewLineage, TrustLevel,
    MAX_TOOL_CONTINUATION_BYTES,
};
mod events;
pub use events::{
    BackgroundSpec, ChainLink, ChatPrefs, ChatPrefsField, ChatPrefsOperation, Event, EventBody,
    MediaRef, OwnerPolicyOutcome, ProfileKeyShare, Seen, EVENT_FORMAT, GENESIS_PREV,
};

#[cfg(test)]
mod tests;

pub mod saved_messages;

mod inbox;
pub use inbox::{InboxFolder, InboxFolderKind, InboxFolders};

pub use annotation::{MediaChange, MediaReplacement, MessagePinChange};
