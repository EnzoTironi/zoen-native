//! Wire envelope for encrypted recovery intents stored in a prepared checkpoint.
use crate::{custody::Custody, RuntimeError};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use relay_admission::managed_images::Prepared;
use serde::{de::DeserializeOwned, Serialize};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct IntentFormat<'a> {
    pub(crate) prefix: &'a str,
    pub(crate) domain: &'a str,
}
impl<'a> IntentFormat<'a> {
    pub(crate) const fn new(prefix: &'a str, domain: &'a str) -> Self {
        Self { prefix, domain }
    }
    pub(crate) fn recognizes(self, prepared: &Prepared) -> bool {
        prepared
            .intent
            .as_deref()
            .is_some_and(|value| value.starts_with(self.prefix))
    }
    pub(crate) fn seal<T: Serialize>(
        self,
        custody: &Custody,
        value: &T,
    ) -> Result<String, RuntimeError> {
        let (_, bytes) = custody.seal(self.domain, value)?;
        let encoded = format!("{}{}", self.prefix, STANDARD.encode(bytes));
        if encoded.len() > Prepared::MAX_INTENT_BYTES {
            return Err(RuntimeError::EvidenceTooLarge);
        }
        Ok(encoded)
    }
    pub(crate) fn open<T: DeserializeOwned>(
        self,
        custody: &Custody,
        prepared: &Prepared,
    ) -> Result<T, RuntimeError> {
        let encoded = prepared
            .intent
            .as_deref()
            .and_then(|value| value.strip_prefix(self.prefix))
            .ok_or(RuntimeError::RestoreUnreconciled)?;
        // Historical decoders apply the bound to the suffix after stripping its marker.
        if encoded.len() > Prepared::MAX_INTENT_BYTES {
            return Err(RuntimeError::EvidenceTooLarge);
        }
        let bytes = STANDARD
            .decode(encoded)
            .map_err(|_| RuntimeError::InvalidBinding)?;
        custody.open(self.domain, None, &bytes)
    }
}

#[cfg(test)]
mod tests;
