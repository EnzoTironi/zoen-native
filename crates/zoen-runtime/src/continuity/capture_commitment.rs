//! Durable refinements of an existing capture subject, in inventory order.
use crate::{hash, RuntimeError};

pub(crate) enum CaptureRefinement {
    Association,
    ToolDecision,
    Publication,
    Receipt,
}

impl CaptureRefinement {
    pub(crate) fn apply(self, previous: &str, observed: &str) -> Result<String, RuntimeError> {
        let domain = match self {
            Self::Association => "runtime-capture-association/1",
            Self::ToolDecision => "runtime-capture-tool/1",
            Self::Publication => "runtime-capture-publication/1",
            Self::Receipt => "runtime-capture-receipt/1",
        };
        let bytes = serde_json::to_vec(&(domain, previous, observed))
            .map_err(|_| RuntimeError::InvalidBinding)?;
        Ok(hash(&bytes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn historical_capture_subject_keeps_each_intermediate_digest() -> Result<(), RuntimeError> {
        use CaptureRefinement::{Association, Publication, Receipt, ToolDecision};
        let mut subject = "0".repeat(64);
        for (phase, byte, expected) in [
            (
                Association,
                "1",
                "0e2a3f137a628b847b006a59b168fd85d47e69d7c7e90e58d723d092df32ac5f",
            ),
            (
                ToolDecision,
                "2",
                "6141239cd544e72df94080080ed6fe5793c1fbbaee0b5e3bc57ef0caa0fce586",
            ),
            (
                ToolDecision,
                "3",
                "d5a34358764bef40187ba8c559a5aca8aa697e03458e04ba96905c6f6d7c998b",
            ),
            (
                Publication,
                "4",
                "46a86e8b30a182ea005bd56a721e7c22221fb95406dc2043eaaeaa0f84784b7c",
            ),
            (
                Receipt,
                "5",
                "22e58bbf825e0cfb2bbf6d14333dc3440b10df70ff82356938cfedda78aaae1b",
            ),
        ] {
            subject = phase.apply(&subject, &byte.repeat(64))?;
            assert_eq!(subject, expected);
        }
        Ok(())
    }
}
