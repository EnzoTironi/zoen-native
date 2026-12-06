//! Independent single-host runtime checkpoints. The owned local directory MUST
//! be excluded from SQL/FDB snapshots and restore. This is not a financial
//! ledger, a network filesystem protocol, or authority to invoke a provider.
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]
mod deployment;
mod digest;
mod file;
mod filesystem;
mod history;
mod lock;
mod operator;
mod originals;
mod publish;
mod state;
mod subjects;
pub use deployment::{Deployment, RuntimeDeployment};
pub use file::{AnchorReader, AnchorWriter, GenerationGuard};
pub use operator::{ManagedPrincipal, ManagedRuntime, OperatorConfig, OperatorDevice};
pub use publish::{
    publish_digest, ConsumePublish, ManagedPublishPermit, PublishCondition, PublishRefusal,
};
pub use state::{Checkpoint, Prepared, Recovery};
pub use subjects::SubjectUpdate;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnchorError {
    Invalid,
    Busy,
    Unavailable,
    Unreconciled,
}
impl std::fmt::Display for AnchorError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Invalid => "invalid managed Images anchor",
            Self::Busy => "managed Images generation is still active",
            Self::Unavailable => "managed Images anchor unavailable",
            Self::Unreconciled => "managed Images stores require reconciliation",
        })
    }
}
impl std::error::Error for AnchorError {}

#[cfg(test)]
mod faults;
#[cfg(test)]
mod tests;
