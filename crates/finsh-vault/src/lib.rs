//! Encrypted secret and access-token storage abstraction for Finsh.

use std::collections::BTreeMap;

use thiserror::Error;

/// Errors returned by secret vault backends.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum VaultError {
    /// Underlying storage backend failed.
    #[error("vault storage error: {0}")]
    Backend(String),
}

/// Platform-agnostic secret storage contract for server access tokens.
pub trait SecretVault {
    /// Stores or replaces a secret under `key`.
    ///
    /// # Errors
    ///
    /// Returns [`VaultError`] if the backend cannot persist the secret.
    fn put(&mut self, key: &str, secret: &str) -> Result<(), VaultError>;

    /// Retrieves a secret by `key`, returning `Ok(None)` when absent.
    ///
    /// # Errors
    ///
    /// Returns [`VaultError`] if the backend cannot read the secret.
    fn get(&self, key: &str) -> Result<Option<String>, VaultError>;

    /// Deletes a secret by `key` if present.
    ///
    /// # Errors
    ///
    /// Returns [`VaultError`] if the backend cannot delete the secret.
    fn delete(&mut self, key: &str) -> Result<(), VaultError>;
}

/// In-memory [`SecretVault`] for headless unit tests and ephemeral sessions.
#[derive(Debug, Default, Clone)]
pub struct MemoryVault {
    entries: BTreeMap<String, String>,
}

impl MemoryVault {
    /// Creates an empty in-memory vault.
    pub fn new() -> Self {
        Self::default()
    }
}

impl SecretVault for MemoryVault {
    fn put(&mut self, key: &str, secret: &str) -> Result<(), VaultError> {
        self.entries.insert(key.to_owned(), secret.to_owned());
        Ok(())
    }

    fn get(&self, key: &str) -> Result<Option<String>, VaultError> {
        Ok(self.entries.get(key).cloned())
    }

    fn delete(&mut self, key: &str) -> Result<(), VaultError> {
        self.entries.remove(key);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_vault_roundtrip() {
        let mut vault = MemoryVault::new();
        vault.put("srv-1", "token-abc").expect("put");
        assert_eq!(
            vault.get("srv-1").expect("get").as_deref(),
            Some("token-abc")
        );
        vault.delete("srv-1").expect("delete");
        assert_eq!(vault.get("srv-1").expect("get after delete"), None);
    }
}
