//! Persisted model-facing names for tools bound to a binary artifact.
use sha2::{Digest, Sha256};

const DIGEST_LEN: usize = 40;

pub(crate) fn model_name(tool: &str, item: &str, recognizes: fn(&str) -> bool) -> Option<String> {
    if item.is_empty()
        || item.len() > 128
        || !item
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        || !recognizes(tool)
    {
        return None;
    }
    let digest = format!("{:x}", Sha256::digest(item.as_bytes()));
    let name = format!("{tool}__{}", &digest[..DIGEST_LEN]);
    (name.len() <= 64).then_some(name)
}

pub(crate) fn is_model_name(name: &str, recognizes: fn(&str) -> bool) -> bool {
    name.rsplit_once("__").is_some_and(|(tool, digest)| {
        digest.len() == DIGEST_LEN
            && digest
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            && recognizes(tool)
    })
}
