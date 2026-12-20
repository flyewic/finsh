//! Local metadata cache, server registry, and offline progress outbox for Finsh.

#[cfg(not(target_arch = "wasm32"))]
mod sqlite;

use std::collections::BTreeMap;

use finsh_core::{
    AccountProfile, LibraryView, MediaItem, ServerId, ServerProfile, SessionSummary, UserId,
};
use thiserror::Error;

#[cfg(not(target_arch = "wasm32"))]
pub use sqlite::SqliteStore;

/// Errors returned by local cache store backends.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum StoreError {
    /// Underlying persistence failure.
    #[error("store error: {0}")]
    Backend(String),
}

/// Platform-agnostic persistence trait (SQLite on native, IndexedDB/memory on web).
pub trait CacheStore {
    /// Inserts or updates a configured server profile.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] if persistence fails.
    fn upsert_server(&mut self, server: ServerProfile) -> Result<(), StoreError>;

    /// Lists all configured server profiles.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] if reading fails.
    fn list_servers(&self) -> Result<Vec<ServerProfile>, StoreError>;

    /// Caches top-level library views for a server.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] if persistence fails.
    fn save_library_views(
        &mut self,
        server_id: &ServerId,
        views: &[LibraryView],
    ) -> Result<(), StoreError>;

    /// Reads cached library views for a server.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] if reading fails.
    fn load_library_views(&self, server_id: &ServerId) -> Result<Vec<LibraryView>, StoreError>;

    /// Caches resumeable ("Continue Watching") items for a server.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] if persistence fails.
    fn save_resume_items(
        &mut self,
        server_id: &ServerId,
        items: &[MediaItem],
    ) -> Result<(), StoreError>;

    /// Reads cached resumeable items for a server.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] if reading fails.
    fn load_resume_items(&self, server_id: &ServerId) -> Result<Vec<MediaItem>, StoreError>;

    /// Persists or clears the active signed-in session summary for restart recovery.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] if persistence fails.
    fn save_active_session(&mut self, session: Option<&SessionSummary>) -> Result<(), StoreError>;

    /// Loads the last active signed-in session summary, if any.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] if reading fails.
    fn load_active_session(&self) -> Result<Option<SessionSummary>, StoreError>;

    /// Inserts or updates a saved multi-profile / multi-server account.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] if persistence fails.
    fn upsert_account(&mut self, account: AccountProfile) -> Result<(), StoreError>;

    /// Lists all saved accounts across all configured servers.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] if reading fails.
    fn list_accounts(&self) -> Result<Vec<AccountProfile>, StoreError>;

    /// Removes a saved account by `(server_id, user_id)`.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] if deletion fails.
    fn remove_account(&mut self, server_id: &ServerId, user_id: &UserId) -> Result<(), StoreError>;
}

/// Deterministic in-memory [`CacheStore`] used in unit tests and web fallback.
#[derive(Debug, Default, Clone)]
pub struct MemoryStore {
    servers: BTreeMap<String, ServerProfile>,
    accounts: BTreeMap<String, AccountProfile>,
    views: BTreeMap<String, Vec<LibraryView>>,
    resume_items: BTreeMap<String, Vec<MediaItem>>,
    active_session: Option<SessionSummary>,
}

impl MemoryStore {
    /// Creates an empty in-memory store.
    pub fn new() -> Self {
        Self::default()
    }
}

impl CacheStore for MemoryStore {
    fn upsert_server(&mut self, server: ServerProfile) -> Result<(), StoreError> {
        self.servers.insert(server.id.0.clone(), server);
        Ok(())
    }

    fn list_servers(&self) -> Result<Vec<ServerProfile>, StoreError> {
        Ok(self.servers.values().cloned().collect())
    }

    fn save_library_views(
        &mut self,
        server_id: &ServerId,
        views: &[LibraryView],
    ) -> Result<(), StoreError> {
        self.views.insert(server_id.0.clone(), views.to_vec());
        Ok(())
    }

    fn load_library_views(&self, server_id: &ServerId) -> Result<Vec<LibraryView>, StoreError> {
        Ok(self.views.get(&server_id.0).cloned().unwrap_or_default())
    }

    fn save_resume_items(
        &mut self,
        server_id: &ServerId,
        items: &[MediaItem],
    ) -> Result<(), StoreError> {
        self.resume_items
            .insert(server_id.0.clone(), items.to_vec());
        Ok(())
    }

    fn load_resume_items(&self, server_id: &ServerId) -> Result<Vec<MediaItem>, StoreError> {
        Ok(self
            .resume_items
            .get(&server_id.0)
            .cloned()
            .unwrap_or_default())
    }

    fn save_active_session(&mut self, session: Option<&SessionSummary>) -> Result<(), StoreError> {
        self.active_session = session.cloned();
        Ok(())
    }

    fn load_active_session(&self) -> Result<Option<SessionSummary>, StoreError> {
        Ok(self.active_session.clone())
    }

    fn upsert_account(&mut self, account: AccountProfile) -> Result<(), StoreError> {
        self.accounts.insert(account.vault_key(), account);
        Ok(())
    }

    fn list_accounts(&self) -> Result<Vec<AccountProfile>, StoreError> {
        Ok(self.accounts.values().cloned().collect())
    }

    fn remove_account(&mut self, server_id: &ServerId, user_id: &UserId) -> Result<(), StoreError> {
        self.accounts
            .remove(&finsh_core::account_vault_key(server_id, user_id));
        Ok(())
    }
}
