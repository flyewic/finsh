//! Local metadata cache, server registry, FTS5 search index, and LRU image cache for Finsh.

#[cfg(not(target_arch = "wasm32"))]
mod sqlite;

use std::collections::BTreeMap;

use finsh_core::{
    AccountProfile, CacheStats, CachedUserDataPatch, HomeHub, ItemDetail, ItemId, LibraryView,
    MediaItem, ServerId, ServerProfile, SessionSummary, UserId,
};
use thiserror::Error;

#[cfg(not(target_arch = "wasm32"))]
pub use sqlite::SqliteStore;

/// Default maximum disk budget for cached artwork files (256 MiB).
pub const DEFAULT_IMAGE_CACHE_MAX_BYTES: u64 = 256 * 1024 * 1024;

/// Errors returned by local cache store backends.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum StoreError {
    /// Underlying persistence failure.
    #[error("store error: {0}")]
    Backend(String),
}

impl From<serde_json::Error> for StoreError {
    fn from(err: serde_json::Error) -> Self {
        Self::Backend(err.to_string())
    }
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

    /// Caches top-level library views for a `(server_id, user_id)` account.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] if persistence fails.
    fn save_library_views(
        &mut self,
        server_id: &ServerId,
        user_id: &UserId,
        views: &[LibraryView],
    ) -> Result<(), StoreError>;

    /// Reads cached library views for a `(server_id, user_id)` account.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] if reading fails.
    fn load_library_views(
        &self,
        server_id: &ServerId,
        user_id: &UserId,
    ) -> Result<Vec<LibraryView>, StoreError>;

    /// Caches resumeable ("Continue Watching") items for a `(server_id, user_id)` account.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] if persistence fails.
    fn save_resume_items(
        &mut self,
        server_id: &ServerId,
        user_id: &UserId,
        items: &[MediaItem],
    ) -> Result<(), StoreError>;

    /// Reads cached resumeable items for a `(server_id, user_id)` account.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] if reading fails.
    fn load_resume_items(
        &self,
        server_id: &ServerId,
        user_id: &UserId,
    ) -> Result<Vec<MediaItem>, StoreError>;

    /// Caches the full [`HomeHub`] payload and indexes its items for `(server_id, user_id)`.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] if persistence fails.
    fn save_home_hub(
        &mut self,
        server_id: &ServerId,
        user_id: &UserId,
        hub: &HomeHub,
    ) -> Result<(), StoreError>;

    /// Reads the cached [`HomeHub`] payload for `(server_id, user_id)`, if present.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] if reading fails.
    fn load_home_hub(
        &self,
        server_id: &ServerId,
        user_id: &UserId,
    ) -> Result<Option<HomeHub>, StoreError>;

    /// Caches a full [`ItemDetail`] record and indexes its core item for `(server_id, user_id)`.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] if persistence fails.
    fn save_item_detail(
        &mut self,
        server_id: &ServerId,
        user_id: &UserId,
        detail: &ItemDetail,
    ) -> Result<(), StoreError>;

    /// Reads a cached [`ItemDetail`] record for `(server_id, user_id, item_id)`.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] if reading fails.
    fn load_item_detail(
        &self,
        server_id: &ServerId,
        user_id: &UserId,
        item_id: &ItemId,
    ) -> Result<Option<ItemDetail>, StoreError>;

    /// Upserts a batch of [`MediaItem`] cards into the local item & search cache.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] if persistence fails.
    fn save_media_items(
        &mut self,
        server_id: &ServerId,
        user_id: &UserId,
        items: &[MediaItem],
    ) -> Result<(), StoreError>;

    /// Searches cached [`MediaItem`] records for `(server_id, user_id)` matching `query`.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] if reading fails.
    fn search_cached_items(
        &self,
        server_id: &ServerId,
        user_id: &UserId,
        query: &str,
        limit: usize,
    ) -> Result<Vec<MediaItem>, StoreError>;

    /// Caches an ordered child list (e.g., `"seasons"`, `"episodes"`, `"similar"`) under `parent_id`.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] if persistence fails.
    fn save_children(
        &mut self,
        server_id: &ServerId,
        user_id: &UserId,
        kind: &str,
        parent_id: &str,
        items: &[MediaItem],
    ) -> Result<(), StoreError>;

    /// Loads a cached child list for `(server_id, user_id, kind, parent_id)`.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] if reading fails.
    fn load_children(
        &self,
        server_id: &ServerId,
        user_id: &UserId,
        kind: &str,
        parent_id: &str,
    ) -> Result<Option<Vec<MediaItem>>, StoreError>;

    /// Applies an optimistic user-data update (`played`, `is_favorite`, `resume_ms`) across cached rows.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] if persistence fails.
    fn update_cached_user_data(
        &mut self,
        server_id: &ServerId,
        user_id: &UserId,
        item_id: &ItemId,
        patch: CachedUserDataPatch,
    ) -> Result<(), StoreError>;

    /// Clears all cached metadata belonging to `(server_id, user_id)`.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] if deletion fails.
    fn clear_account_cache(
        &mut self,
        server_id: &ServerId,
        user_id: &UserId,
    ) -> Result<(), StoreError>;

    /// Clears all cached metadata and artwork files while preserving servers, accounts, and sessions.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] if deletion fails.
    fn clear_all_caches(&mut self) -> Result<(), StoreError>;

    /// Returns aggregate counts and disk usage for the local cache.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] if reading fails.
    fn cache_stats(&self) -> Result<CacheStats, StoreError>;

    /// Looks up a cached artwork file by `cache_key`, returning a `file://` URI if present on disk.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] if reading fails.
    fn lookup_image_uri(&mut self, _cache_key: &str) -> Result<Option<String>, StoreError> {
        Ok(None)
    }

    /// Saves artwork `bytes` under `cache_key` (evicting LRU entries past `max_cache_bytes`),
    /// returning its `file://` URI when disk caching is enabled.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] if persistence fails.
    fn save_image_bytes(
        &mut self,
        _cache_key: &str,
        _ext: &str,
        _bytes: &[u8],
        _max_cache_bytes: u64,
    ) -> Result<Option<String>, StoreError> {
        Ok(None)
    }

    /// Saves an opaque JSON payload under `(scope, bucket)` with a creation timestamp.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] if persistence fails.
    fn save_scoped_json(
        &mut self,
        _scope: &str,
        _bucket: &str,
        _payload_json: &str,
    ) -> Result<(), StoreError> {
        Ok(())
    }

    /// Loads a previously saved JSON payload under `(scope, bucket)`, returning `None` if missing
    /// or older than `max_age_secs`.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] if reading fails.
    fn load_scoped_json(
        &self,
        _scope: &str,
        _bucket: &str,
        _max_age_secs: Option<u64>,
    ) -> Result<Option<String>, StoreError> {
        Ok(None)
    }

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

pub(crate) fn apply_user_data_patch(item: &mut MediaItem, patch: CachedUserDataPatch) {
    if let Some(played) = patch.played {
        item.played = played;
        if played {
            item.resume_ms = 0;
        }
    }
    if let Some(fav) = patch.is_favorite {
        item.is_favorite = fav;
    }
    if let Some(resume_ms) = patch.resume_ms {
        item.resume_ms = resume_ms;
    }
}

pub(crate) fn apply_patch_to_home_hub(
    hub: &mut HomeHub,
    item_id: &ItemId,
    patch: CachedUserDataPatch,
) -> bool {
    let mut changed = false;
    for list in [
        &mut hub.continue_watching,
        &mut hub.next_up,
        &mut hub.recently_added,
    ] {
        for item in &mut *list {
            if item.id == *item_id {
                apply_user_data_patch(item, patch);
                changed = true;
            }
        }
    }
    for row in &mut hub.latest_by_library {
        for item in &mut row.items {
            if item.id == *item_id {
                apply_user_data_patch(item, patch);
                changed = true;
            }
        }
    }
    changed
}

/// Deterministic in-memory [`CacheStore`] used in unit tests and web fallback.
#[derive(Debug, Default, Clone)]
pub struct MemoryStore {
    servers: BTreeMap<String, ServerProfile>,
    accounts: BTreeMap<String, AccountProfile>,
    views: BTreeMap<String, Vec<LibraryView>>,
    resume_items: BTreeMap<String, Vec<MediaItem>>,
    home_hubs: BTreeMap<String, HomeHub>,
    items: BTreeMap<(String, String), MediaItem>,
    details: BTreeMap<(String, String), ItemDetail>,
    children: BTreeMap<(String, String, String), Vec<MediaItem>>,
    scoped_json: BTreeMap<(String, String), String>,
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
        let mut servers: Vec<ServerProfile> = self.servers.values().cloned().collect();
        servers.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(servers)
    }

    fn save_library_views(
        &mut self,
        server_id: &ServerId,
        user_id: &UserId,
        views: &[LibraryView],
    ) -> Result<(), StoreError> {
        self.views.insert(
            finsh_core::account_vault_key(server_id, user_id),
            views.to_vec(),
        );
        Ok(())
    }

    fn load_library_views(
        &self,
        server_id: &ServerId,
        user_id: &UserId,
    ) -> Result<Vec<LibraryView>, StoreError> {
        Ok(self
            .views
            .get(&finsh_core::account_vault_key(server_id, user_id))
            .cloned()
            .unwrap_or_default())
    }

    fn save_resume_items(
        &mut self,
        server_id: &ServerId,
        user_id: &UserId,
        items: &[MediaItem],
    ) -> Result<(), StoreError> {
        self.resume_items.insert(
            finsh_core::account_vault_key(server_id, user_id),
            items.to_vec(),
        );
        Ok(())
    }

    fn load_resume_items(
        &self,
        server_id: &ServerId,
        user_id: &UserId,
    ) -> Result<Vec<MediaItem>, StoreError> {
        Ok(self
            .resume_items
            .get(&finsh_core::account_vault_key(server_id, user_id))
            .cloned()
            .unwrap_or_default())
    }

    fn save_home_hub(
        &mut self,
        server_id: &ServerId,
        user_id: &UserId,
        hub: &HomeHub,
    ) -> Result<(), StoreError> {
        let scope = finsh_core::account_vault_key(server_id, user_id);
        self.views.insert(scope.clone(), hub.libraries.clone());
        self.resume_items
            .insert(scope.clone(), hub.continue_watching.clone());
        self.home_hubs.insert(scope.clone(), hub.clone());
        for item in hub
            .continue_watching
            .iter()
            .chain(hub.next_up.iter())
            .chain(hub.recently_added.iter())
            .chain(hub.latest_by_library.iter().flat_map(|r| r.items.iter()))
        {
            self.items
                .insert((scope.clone(), item.id.0.clone()), item.clone());
        }
        Ok(())
    }

    fn load_home_hub(
        &self,
        server_id: &ServerId,
        user_id: &UserId,
    ) -> Result<Option<HomeHub>, StoreError> {
        let scope = finsh_core::account_vault_key(server_id, user_id);
        Ok(self.home_hubs.get(&scope).cloned())
    }

    fn save_item_detail(
        &mut self,
        server_id: &ServerId,
        user_id: &UserId,
        detail: &ItemDetail,
    ) -> Result<(), StoreError> {
        let scope = finsh_core::account_vault_key(server_id, user_id);
        self.items.insert(
            (scope.clone(), detail.item.id.0.clone()),
            detail.item.clone(),
        );
        self.details
            .insert((scope, detail.item.id.0.clone()), detail.clone());
        Ok(())
    }

    fn load_item_detail(
        &self,
        server_id: &ServerId,
        user_id: &UserId,
        item_id: &ItemId,
    ) -> Result<Option<ItemDetail>, StoreError> {
        let scope = finsh_core::account_vault_key(server_id, user_id);
        Ok(self.details.get(&(scope, item_id.0.clone())).cloned())
    }

    fn save_media_items(
        &mut self,
        server_id: &ServerId,
        user_id: &UserId,
        items: &[MediaItem],
    ) -> Result<(), StoreError> {
        let scope = finsh_core::account_vault_key(server_id, user_id);
        for item in items {
            self.items
                .insert((scope.clone(), item.id.0.clone()), item.clone());
        }
        Ok(())
    }

    fn search_cached_items(
        &self,
        server_id: &ServerId,
        user_id: &UserId,
        query: &str,
        limit: usize,
    ) -> Result<Vec<MediaItem>, StoreError> {
        let trimmed = query.trim().to_ascii_lowercase();
        if trimmed.is_empty() || limit == 0 {
            return Ok(Vec::new());
        }
        let scope = finsh_core::account_vault_key(server_id, user_id);
        let mut results: Vec<MediaItem> = self
            .items
            .iter()
            .filter(|((s, _), item)| {
                s == &scope
                    && (item.title.to_ascii_lowercase().contains(&trimmed)
                        || item
                            .subtitle
                            .as_deref()
                            .is_some_and(|sub| sub.to_ascii_lowercase().contains(&trimmed)))
            })
            .map(|(_, item)| item.clone())
            .collect();
        results.sort_by(|a, b| a.title.cmp(&b.title));
        results.truncate(limit);
        Ok(results)
    }

    fn save_children(
        &mut self,
        server_id: &ServerId,
        user_id: &UserId,
        kind: &str,
        parent_id: &str,
        items: &[MediaItem],
    ) -> Result<(), StoreError> {
        let scope = finsh_core::account_vault_key(server_id, user_id);
        self.children.insert(
            (scope.clone(), kind.to_owned(), parent_id.to_owned()),
            items.to_vec(),
        );
        for item in items {
            self.items
                .insert((scope.clone(), item.id.0.clone()), item.clone());
        }
        Ok(())
    }

    fn load_children(
        &self,
        server_id: &ServerId,
        user_id: &UserId,
        kind: &str,
        parent_id: &str,
    ) -> Result<Option<Vec<MediaItem>>, StoreError> {
        let scope = finsh_core::account_vault_key(server_id, user_id);
        Ok(self
            .children
            .get(&(scope, kind.to_owned(), parent_id.to_owned()))
            .cloned())
    }

    fn update_cached_user_data(
        &mut self,
        server_id: &ServerId,
        user_id: &UserId,
        item_id: &ItemId,
        patch: CachedUserDataPatch,
    ) -> Result<(), StoreError> {
        let scope = finsh_core::account_vault_key(server_id, user_id);
        if let Some(item) = self.items.get_mut(&(scope.clone(), item_id.0.clone())) {
            apply_user_data_patch(item, patch);
        }
        if let Some(detail) = self.details.get_mut(&(scope.clone(), item_id.0.clone())) {
            apply_user_data_patch(&mut detail.item, patch);
        }
        if let Some(hub) = self.home_hubs.get_mut(&scope) {
            let _ = apply_patch_to_home_hub(hub, item_id, patch);
        }
        for ((s, _, _), list) in &mut self.children {
            if s == &scope {
                for item in &mut *list {
                    if item.id == *item_id {
                        apply_user_data_patch(item, patch);
                    }
                }
            }
        }
        Ok(())
    }

    fn clear_account_cache(
        &mut self,
        server_id: &ServerId,
        user_id: &UserId,
    ) -> Result<(), StoreError> {
        let scope = finsh_core::account_vault_key(server_id, user_id);
        self.views.remove(&scope);
        self.resume_items.remove(&scope);
        self.home_hubs.remove(&scope);
        self.items.retain(|(s, _), _| s != &scope);
        self.details.retain(|(s, _), _| s != &scope);
        self.children.retain(|(s, _, _), _| s != &scope);
        self.scoped_json.retain(|(s, _), _| s != &scope);
        Ok(())
    }

    fn clear_all_caches(&mut self) -> Result<(), StoreError> {
        self.views.clear();
        self.resume_items.clear();
        self.home_hubs.clear();
        self.items.clear();
        self.details.clear();
        self.children.clear();
        self.scoped_json.clear();
        Ok(())
    }

    fn save_scoped_json(
        &mut self,
        scope: &str,
        bucket: &str,
        payload_json: &str,
    ) -> Result<(), StoreError> {
        self.scoped_json.insert(
            (scope.to_owned(), bucket.to_owned()),
            payload_json.to_owned(),
        );
        Ok(())
    }

    fn load_scoped_json(
        &self,
        scope: &str,
        bucket: &str,
        _max_age_secs: Option<u64>,
    ) -> Result<Option<String>, StoreError> {
        Ok(self
            .scoped_json
            .get(&(scope.to_owned(), bucket.to_owned()))
            .cloned())
    }

    fn cache_stats(&self) -> Result<CacheStats, StoreError> {
        Ok(CacheStats {
            item_count: u64::try_from(self.items.len()).unwrap_or(u64::MAX),
            detail_count: u64::try_from(self.details.len()).unwrap_or(u64::MAX),
            image_count: 0,
            image_bytes: 0,
        })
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
