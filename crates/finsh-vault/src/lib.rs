//! Secret and access-token storage abstraction for Finsh.

use std::collections::BTreeMap;
#[cfg(not(target_arch = "wasm32"))]
use std::fs;
#[cfg(not(target_arch = "wasm32"))]
use std::path::{Path, PathBuf};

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

/// Atomic, owner-only (`0600` on Unix) file-backed [`SecretVault`] for native targets.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug)]
pub struct FileVault {
    path: PathBuf,
    entries: BTreeMap<String, String>,
}

#[cfg(not(target_arch = "wasm32"))]
impl FileVault {
    /// Opens or initializes a [`FileVault`] at `path`.
    ///
    /// # Errors
    ///
    /// Returns [`VaultError`] if an existing file cannot be read or parsed.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, VaultError> {
        let path = path.as_ref().to_path_buf();
        let entries = if path.exists() {
            let raw = fs::read_to_string(&path)
                .map_err(|err| VaultError::Backend(format!("read {}: {err}", path.display())))?;
            serde_json::from_str(&raw)
                .map_err(|err| VaultError::Backend(format!("parse {}: {err}", path.display())))?
        } else {
            BTreeMap::new()
        };
        Ok(Self { path, entries })
    }

    fn persist(&self) -> Result<(), VaultError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)
                .map_err(|err| VaultError::Backend(format!("mkdir {}: {err}", parent.display())))?;
        }
        let payload = serde_json::to_string_pretty(&self.entries)
            .map_err(|err| VaultError::Backend(err.to_string()))?;
        let tmp = self.path.with_extension("tmp");
        write_restricted(&tmp, payload.as_bytes())?;
        fs::rename(&tmp, &self.path)
            .map_err(|err| VaultError::Backend(format!("rename {}: {err}", self.path.display())))?;
        Ok(())
    }
}

#[cfg(all(unix, not(target_arch = "wasm32")))]
fn write_restricted(path: &Path, bytes: &[u8]) -> Result<(), VaultError> {
    use std::io::Write as _;
    use std::os::unix::fs::OpenOptionsExt as _;

    let mut file = fs::OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .mode(0o600)
        .open(path)
        .map_err(|err| VaultError::Backend(format!("open {}: {err}", path.display())))?;
    file.write_all(bytes)
        .map_err(|err| VaultError::Backend(format!("write {}: {err}", path.display())))?;
    file.sync_all()
        .map_err(|err| VaultError::Backend(format!("sync {}: {err}", path.display())))?;
    Ok(())
}

#[cfg(all(not(unix), not(target_arch = "wasm32")))]
fn write_restricted(path: &Path, bytes: &[u8]) -> Result<(), VaultError> {
    fs::write(path, bytes)
        .map_err(|err| VaultError::Backend(format!("write {}: {err}", path.display())))
}

#[cfg(not(target_arch = "wasm32"))]
impl SecretVault for FileVault {
    fn put(&mut self, key: &str, secret: &str) -> Result<(), VaultError> {
        self.entries.insert(key.to_owned(), secret.to_owned());
        self.persist()
    }

    fn get(&self, key: &str) -> Result<Option<String>, VaultError> {
        Ok(self.entries.get(key).cloned())
    }

    fn delete(&mut self, key: &str) -> Result<(), VaultError> {
        self.entries.remove(key);
        self.persist()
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

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn file_vault_persists_across_reopen() {
        let dir = std::env::temp_dir().join(format!("finsh-vault-test-{}", std::process::id()));
        let path = dir.join("vault.json");
        if dir.exists() {
            fs::remove_dir_all(&dir).expect("clean prior test dir");
        }

        {
            let mut vault = FileVault::open(&path).expect("open new vault");
            vault.put("srv-1", "tok-999").expect("put token");
        }
        {
            let mut vault = FileVault::open(&path).expect("reopen vault");
            assert_eq!(vault.get("srv-1").expect("get").as_deref(), Some("tok-999"));
            vault.delete("srv-1").expect("delete");
            assert_eq!(vault.get("srv-1").expect("after delete"), None);
        }

        fs::remove_dir_all(&dir).expect("clean test dir");
    }
}
