//! WAL-mode SQLite implementation of [`CacheStore`] with FTS5 search and LRU disk image cache.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use finsh_core::{
    AccountProfile, CacheStats, CachedUserDataPatch, HomeHub, ItemDetail, ItemId, LibraryView,
    MediaItem, ServerId, ServerProfile, SessionSummary, UserId,
};
use rusqlite::{Connection, OptionalExtension as _, params};

use crate::{CacheStore, StoreError, apply_patch_to_home_hub, apply_user_data_patch};

const META_SCOPE: &str = "__meta__";
static TMP_SEQ: AtomicU64 = AtomicU64::new(1);

impl From<rusqlite::Error> for StoreError {
    fn from(err: rusqlite::Error) -> Self {
        Self::Backend(err.to_string())
    }
}

fn unix_now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

fn fnv1a_hex(input: &str) -> String {
    let mut h1: u64 = 0xcbf2_9ce4_8422_2325;
    let mut h2: u64 = 0x8422_2325_cbf2_9ce4;
    for &b in input.as_bytes() {
        h1 ^= u64::from(b);
        h1 = h1.wrapping_mul(0x0000_0100_0000_01b3);
        h2 = h2.wrapping_mul(0x0000_0100_0000_01b3);
        h2 ^= u64::from(b);
    }
    format!("{h1:016x}{h2:016x}")
}

fn hex_nibble(n: u8) -> char {
    match n & 0x0f {
        0..=9 => char::from(b'0' + (n & 0x0f)),
        v => char::from(b'A' + (v - 10)),
    }
}

fn push_pct_encoded(out: &mut String, b: u8) {
    out.push('%');
    out.push(hex_nibble(b >> 4));
    out.push(hex_nibble(b));
}

fn path_to_file_uri(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let mut encoded = String::with_capacity(raw.len() + 16);
    encoded.push_str("file://");
    #[cfg(windows)]
    {
        let normalized = raw.replace('\\', "/");
        if !normalized.starts_with('/') {
            encoded.push('/');
        }
        for seg in normalized.split('/') {
            if !encoded.ends_with('/') {
                encoded.push('/');
            }
            for b in seg.as_bytes() {
                if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~' | b':') {
                    encoded.push(char::from(*b));
                } else {
                    push_pct_encoded(&mut encoded, *b);
                }
            }
        }
    }
    #[cfg(not(windows))]
    {
        for b in raw.as_bytes() {
            if b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.' | b'~') {
                encoded.push(char::from(*b));
            } else {
                push_pct_encoded(&mut encoded, *b);
            }
        }
    }
    encoded
}

fn sanitize_ext(ext: &str) -> &str {
    if !ext.is_empty() && ext.len() <= 8 && ext.bytes().all(|b| b.is_ascii_alphanumeric()) {
        ext
    } else {
        "img"
    }
}

fn build_fts_query(raw: &str) -> Option<String> {
    let mut parts = Vec::new();
    for token in raw.split_whitespace() {
        let cleaned: String = token
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-')
            .collect();
        if !cleaned.is_empty() {
            parts.push(format!("\"{cleaned}\"*"));
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" "))
    }
}

/// SQLite-backed [`CacheStore`] using WAL journaling, FTS5 search, and optional LRU disk image cache.
#[derive(Debug)]
pub struct SqliteStore {
    conn: Connection,
    images_dir: Option<PathBuf>,
}

impl SqliteStore {
    /// Opens or creates a SQLite cache database at `path` (with disk image cache beside it).
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] if the database cannot be opened or initialized.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, StoreError> {
        let path = path.as_ref();
        let images_dir = path.parent().map_or_else(
            || PathBuf::from("images"),
            |parent| {
                if parent.as_os_str().is_empty() {
                    PathBuf::from("images")
                } else {
                    parent.join("images")
                }
            },
        );
        Self::open_with_image_dir(path, images_dir)
    }

    /// Opens or creates a SQLite cache database at `path` with cached artwork stored in `images_dir`.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] if the database cannot be opened or initialized.
    pub fn open_with_image_dir(
        path: impl AsRef<Path>,
        images_dir: impl AsRef<Path>,
    ) -> Result<Self, StoreError> {
        let path = path.as_ref();
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            let created_parent = !parent.exists();
            fs::create_dir_all(parent)
                .map_err(|err| StoreError::Backend(format!("mkdir {}: {err}", parent.display())))?;
            #[cfg(unix)]
            if created_parent {
                use std::os::unix::fs::PermissionsExt as _;
                fs::set_permissions(parent, fs::Permissions::from_mode(0o700)).map_err(|err| {
                    StoreError::Backend(format!("chmod {}: {err}", parent.display()))
                })?;
            }
            #[cfg(not(unix))]
            let _ = created_parent;
        }
        let conn = Connection::open(path)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            fs::set_permissions(path, fs::Permissions::from_mode(0o600))
                .map_err(|err| StoreError::Backend(format!("chmod {}: {err}", path.display())))?;
        }
        Self::init(conn, Some(images_dir.as_ref().to_path_buf()))
    }

    /// Opens an in-memory SQLite database for deterministic tests.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] if schema initialization fails.
    pub fn open_in_memory() -> Result<Self, StoreError> {
        let conn = Connection::open_in_memory()?;
        Self::init(conn, None)
    }

    fn init(conn: Connection, images_dir: Option<PathBuf>) -> Result<Self, StoreError> {
        conn.execute_batch(
            "PRAGMA busy_timeout = 5000;
             PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA temp_store = MEMORY;
             PRAGMA cache_size = -16384;
             CREATE TABLE IF NOT EXISTS servers (
                 id TEXT PRIMARY KEY,
                 name TEXT NOT NULL,
                 base_url TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS accounts (
                 account_key TEXT PRIMARY KEY,
                 payload_json TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS kv_cache (
                 server_id TEXT NOT NULL,
                 bucket TEXT NOT NULL,
                 payload_json TEXT NOT NULL,
                 PRIMARY KEY (server_id, bucket)
             );
             CREATE TABLE IF NOT EXISTS cached_items (
                 scope TEXT NOT NULL,
                 item_id TEXT NOT NULL,
                 title TEXT NOT NULL,
                 subtitle TEXT NOT NULL,
                 played INTEGER NOT NULL,
                 is_favorite INTEGER NOT NULL,
                 resume_ms INTEGER NOT NULL,
                 updated_at INTEGER NOT NULL,
                 payload_json TEXT NOT NULL,
                 PRIMARY KEY (scope, item_id)
             );
             CREATE VIRTUAL TABLE IF NOT EXISTS cached_items_fts USING fts5(
                 scope UNINDEXED,
                 item_id UNINDEXED,
                 title,
                 subtitle
             );
             CREATE TABLE IF NOT EXISTS cached_details (
                 scope TEXT NOT NULL,
                 item_id TEXT NOT NULL,
                 updated_at INTEGER NOT NULL,
                 payload_json TEXT NOT NULL,
                 PRIMARY KEY (scope, item_id)
             );
             CREATE TABLE IF NOT EXISTS cached_children (
                 scope TEXT NOT NULL,
                 kind TEXT NOT NULL,
                 parent_id TEXT NOT NULL,
                 updated_at INTEGER NOT NULL,
                 payload_json TEXT NOT NULL,
                 PRIMARY KEY (scope, kind, parent_id)
             );
             CREATE TABLE IF NOT EXISTS image_cache (
                 cache_key TEXT PRIMARY KEY,
                 rel_path TEXT NOT NULL,
                 bytes INTEGER NOT NULL,
                 last_used_at INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_image_cache_lru ON image_cache (last_used_at ASC);",
        )?;
        Ok(Self { conn, images_dir })
    }

    fn save_bucket<T: serde::Serialize + ?Sized>(
        &mut self,
        scope: &str,
        bucket: &str,
        value: &T,
    ) -> Result<(), StoreError> {
        let json = serde_json::to_string(value)?;
        let mut stmt = self.conn.prepare_cached(
            "INSERT INTO kv_cache (server_id, bucket, payload_json)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(server_id, bucket) DO UPDATE SET payload_json = excluded.payload_json",
        )?;
        stmt.execute(params![scope, bucket, json])?;
        Ok(())
    }

    fn load_bucket_opt<T: serde::de::DeserializeOwned>(
        &self,
        scope: &str,
        bucket: &str,
    ) -> Result<Option<T>, StoreError> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT payload_json FROM kv_cache WHERE server_id = ?1 AND bucket = ?2",
        )?;
        let row: Option<String> = stmt
            .query_row(params![scope, bucket], |r| r.get(0))
            .optional()?;
        row.map(|json| serde_json::from_str(&json).map_err(StoreError::from))
            .transpose()
    }

    fn load_bucket<T: serde::de::DeserializeOwned + Default>(
        &self,
        scope: &str,
        bucket: &str,
    ) -> Result<T, StoreError> {
        Ok(self.load_bucket_opt(scope, bucket)?.unwrap_or_default())
    }

    fn upsert_media_items_tx(
        &mut self,
        scope: &str,
        items: &[MediaItem],
    ) -> Result<(), StoreError> {
        if items.is_empty() {
            return Ok(());
        }
        let now = unix_now_ms();
        let tx = self.conn.transaction()?;
        {
            let mut upsert = tx.prepare_cached(
                "INSERT INTO cached_items (scope, item_id, title, subtitle, played, is_favorite, resume_ms, updated_at, payload_json)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                 ON CONFLICT(scope, item_id) DO UPDATE SET
                     title = excluded.title,
                     subtitle = excluded.subtitle,
                     played = excluded.played,
                     is_favorite = excluded.is_favorite,
                     resume_ms = excluded.resume_ms,
                     updated_at = excluded.updated_at,
                     payload_json = excluded.payload_json",
            )?;
            let mut del_fts = tx
                .prepare_cached("DELETE FROM cached_items_fts WHERE scope = ?1 AND item_id = ?2")?;
            let mut ins_fts = tx.prepare_cached(
                "INSERT INTO cached_items_fts (scope, item_id, title, subtitle) VALUES (?1, ?2, ?3, ?4)",
            )?;

            for item in items {
                let subtitle = item.subtitle.as_deref().unwrap_or("");
                let played = i64::from(item.played);
                let is_favorite = i64::from(item.is_favorite);
                let resume_ms = i64::try_from(item.resume_ms).unwrap_or(i64::MAX);
                let json = serde_json::to_string(item)?;
                upsert.execute(params![
                    scope,
                    item.id.0,
                    item.title,
                    subtitle,
                    played,
                    is_favorite,
                    resume_ms,
                    now,
                    json
                ])?;
                del_fts.execute(params![scope, item.id.0])?;
                ins_fts.execute(params![scope, item.id.0, item.title, subtitle])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    fn evict_images_to_budget(
        &mut self,
        images_dir: &Path,
        max_cache_bytes: u64,
    ) -> Result<(), StoreError> {
        let total: i64 =
            self.conn
                .query_row("SELECT COALESCE(SUM(bytes), 0) FROM image_cache", [], |r| {
                    r.get(0)
                })?;
        let mut current = u64::try_from(total).unwrap_or(0);
        if current <= max_cache_bytes {
            return Ok(());
        }
        let victims: Vec<(String, String, u64)> = {
            let mut stmt = self.conn.prepare_cached(
                "SELECT cache_key, rel_path, bytes FROM image_cache ORDER BY last_used_at ASC",
            )?;
            let rows = stmt.query_map([], |r| {
                let bytes = u64::try_from(r.get::<_, i64>(2)?).unwrap_or(0);
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, bytes))
            })?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            out
        };
        let mut del = self
            .conn
            .prepare_cached("DELETE FROM image_cache WHERE cache_key = ?1")?;
        for (key, rel_path, bytes) in victims {
            if current <= max_cache_bytes {
                break;
            }
            del.execute(params![key])?;
            drop(fs::remove_file(images_dir.join(rel_path)));
            current = current.saturating_sub(bytes);
        }
        Ok(())
    }
}

impl CacheStore for SqliteStore {
    fn upsert_server(&mut self, server: ServerProfile) -> Result<(), StoreError> {
        let mut stmt = self.conn.prepare_cached(
            "INSERT INTO servers (id, name, base_url)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(id) DO UPDATE SET name = excluded.name, base_url = excluded.base_url",
        )?;
        stmt.execute(params![server.id.0, server.name, server.base_url])?;
        Ok(())
    }

    fn list_servers(&self) -> Result<Vec<ServerProfile>, StoreError> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT id, name, base_url FROM servers ORDER BY name ASC")?;
        let rows = stmt.query_map([], |row| {
            Ok(ServerProfile {
                id: ServerId(row.get(0)?),
                name: row.get(1)?,
                base_url: row.get(2)?,
            })
        })?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item?);
        }
        Ok(out)
    }

    fn save_library_views(
        &mut self,
        server_id: &ServerId,
        user_id: &UserId,
        views: &[LibraryView],
    ) -> Result<(), StoreError> {
        let scope = finsh_core::account_vault_key(server_id, user_id);
        self.save_bucket(&scope, "library_views", views)
    }

    fn load_library_views(
        &self,
        server_id: &ServerId,
        user_id: &UserId,
    ) -> Result<Vec<LibraryView>, StoreError> {
        let scope = finsh_core::account_vault_key(server_id, user_id);
        self.load_bucket(&scope, "library_views")
    }

    fn save_resume_items(
        &mut self,
        server_id: &ServerId,
        user_id: &UserId,
        items: &[MediaItem],
    ) -> Result<(), StoreError> {
        let scope = finsh_core::account_vault_key(server_id, user_id);
        self.save_bucket(&scope, "resume_items", items)?;
        self.upsert_media_items_tx(&scope, items)
    }

    fn load_resume_items(
        &self,
        server_id: &ServerId,
        user_id: &UserId,
    ) -> Result<Vec<MediaItem>, StoreError> {
        let scope = finsh_core::account_vault_key(server_id, user_id);
        self.load_bucket(&scope, "resume_items")
    }

    fn save_home_hub(
        &mut self,
        server_id: &ServerId,
        user_id: &UserId,
        hub: &HomeHub,
    ) -> Result<(), StoreError> {
        let scope = finsh_core::account_vault_key(server_id, user_id);
        self.save_bucket(&scope, "library_views", &hub.libraries)?;
        self.save_bucket(&scope, "resume_items", &hub.continue_watching)?;
        self.save_bucket(&scope, "home_hub", hub)?;
        let all_items: Vec<MediaItem> = hub
            .continue_watching
            .iter()
            .chain(hub.next_up.iter())
            .chain(hub.recently_added.iter())
            .chain(hub.latest_by_library.iter().flat_map(|r| r.items.iter()))
            .cloned()
            .collect();
        self.upsert_media_items_tx(&scope, &all_items)
    }

    fn load_home_hub(
        &self,
        server_id: &ServerId,
        user_id: &UserId,
    ) -> Result<Option<HomeHub>, StoreError> {
        let scope = finsh_core::account_vault_key(server_id, user_id);
        self.load_bucket_opt(&scope, "home_hub")
    }

    fn save_item_detail(
        &mut self,
        server_id: &ServerId,
        user_id: &UserId,
        detail: &ItemDetail,
    ) -> Result<(), StoreError> {
        let scope = finsh_core::account_vault_key(server_id, user_id);
        let now = unix_now_ms();
        let json = serde_json::to_string(detail)?;
        {
            let mut stmt = self.conn.prepare_cached(
                "INSERT INTO cached_details (scope, item_id, updated_at, payload_json)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(scope, item_id) DO UPDATE SET
                     updated_at = excluded.updated_at,
                     payload_json = excluded.payload_json",
            )?;
            stmt.execute(params![scope, detail.item.id.0, now, json])?;
        }
        self.upsert_media_items_tx(&scope, std::slice::from_ref(&detail.item))
    }

    fn load_item_detail(
        &self,
        server_id: &ServerId,
        user_id: &UserId,
        item_id: &ItemId,
    ) -> Result<Option<ItemDetail>, StoreError> {
        let scope = finsh_core::account_vault_key(server_id, user_id);
        let mut stmt = self.conn.prepare_cached(
            "SELECT payload_json FROM cached_details WHERE scope = ?1 AND item_id = ?2",
        )?;
        let row: Option<String> = stmt
            .query_row(params![scope, item_id.0], |r| r.get(0))
            .optional()?;
        row.map(|json| serde_json::from_str(&json).map_err(StoreError::from))
            .transpose()
    }

    fn save_media_items(
        &mut self,
        server_id: &ServerId,
        user_id: &UserId,
        items: &[MediaItem],
    ) -> Result<(), StoreError> {
        let scope = finsh_core::account_vault_key(server_id, user_id);
        self.upsert_media_items_tx(&scope, items)
    }

    fn search_cached_items(
        &self,
        server_id: &ServerId,
        user_id: &UserId,
        query: &str,
        limit: usize,
    ) -> Result<Vec<MediaItem>, StoreError> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        let Some(fts_query) = build_fts_query(query) else {
            return Ok(Vec::new());
        };
        let scope = finsh_core::account_vault_key(server_id, user_id);
        let limit_i64 = i64::try_from(limit).unwrap_or(i64::MAX);
        let mut stmt = self.conn.prepare_cached(
            "SELECT c.payload_json
             FROM cached_items_fts f
             JOIN cached_items c ON c.scope = f.scope AND c.item_id = f.item_id
             WHERE f.scope = ?1 AND cached_items_fts MATCH ?2
             ORDER BY bm25(cached_items_fts), c.title ASC
             LIMIT ?3",
        )?;
        let rows = stmt.query_map(params![scope, fts_query, limit_i64], |r| {
            r.get::<_, String>(0)
        })?;
        let mut out = Vec::new();
        for row in rows {
            let json = row?;
            out.push(serde_json::from_str(&json)?);
        }
        Ok(out)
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
        let now = unix_now_ms();
        let json = serde_json::to_string(items)?;
        {
            let mut stmt = self.conn.prepare_cached(
                "INSERT INTO cached_children (scope, kind, parent_id, updated_at, payload_json)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(scope, kind, parent_id) DO UPDATE SET
                     updated_at = excluded.updated_at,
                     payload_json = excluded.payload_json",
            )?;
            stmt.execute(params![scope, kind, parent_id, now, json])?;
        }
        self.upsert_media_items_tx(&scope, items)
    }

    fn load_children(
        &self,
        server_id: &ServerId,
        user_id: &UserId,
        kind: &str,
        parent_id: &str,
    ) -> Result<Option<Vec<MediaItem>>, StoreError> {
        let scope = finsh_core::account_vault_key(server_id, user_id);
        let mut stmt = self.conn.prepare_cached(
            "SELECT payload_json FROM cached_children WHERE scope = ?1 AND kind = ?2 AND parent_id = ?3",
        )?;
        let row: Option<String> = stmt
            .query_row(params![scope, kind, parent_id], |r| r.get(0))
            .optional()?;
        row.map(|json| serde_json::from_str(&json).map_err(StoreError::from))
            .transpose()
    }

    fn update_cached_user_data(
        &mut self,
        server_id: &ServerId,
        user_id: &UserId,
        item_id: &ItemId,
        patch: CachedUserDataPatch,
    ) -> Result<(), StoreError> {
        let scope = finsh_core::account_vault_key(server_id, user_id);
        let existing_item: Option<String> = {
            let mut stmt = self.conn.prepare_cached(
                "SELECT payload_json FROM cached_items WHERE scope = ?1 AND item_id = ?2",
            )?;
            stmt.query_row(params![scope, item_id.0], |r| r.get(0))
                .optional()?
        };
        if let Some(json) = existing_item {
            let mut item: MediaItem = serde_json::from_str(&json)?;
            apply_user_data_patch(&mut item, patch);
            self.upsert_media_items_tx(&scope, std::slice::from_ref(&item))?;
        }

        if let Some(mut detail) = self.load_item_detail(server_id, user_id, item_id)? {
            apply_user_data_patch(&mut detail.item, patch);
            self.save_item_detail(server_id, user_id, &detail)?;
        }

        if let Some(mut hub) = self.load_home_hub(server_id, user_id)?
            && apply_patch_to_home_hub(&mut hub, item_id, patch)
        {
            self.save_bucket(&scope, "home_hub", &hub)?;
            self.save_bucket(&scope, "resume_items", &hub.continue_watching)?;
        }
        Ok(())
    }

    fn clear_account_cache(
        &mut self,
        server_id: &ServerId,
        user_id: &UserId,
    ) -> Result<(), StoreError> {
        let scope = finsh_core::account_vault_key(server_id, user_id);
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM kv_cache WHERE server_id = ?1", params![scope])?;
        tx.execute("DELETE FROM cached_items WHERE scope = ?1", params![scope])?;
        tx.execute(
            "DELETE FROM cached_items_fts WHERE scope = ?1",
            params![scope],
        )?;
        tx.execute(
            "DELETE FROM cached_details WHERE scope = ?1",
            params![scope],
        )?;
        tx.execute(
            "DELETE FROM cached_children WHERE scope = ?1",
            params![scope],
        )?;
        tx.commit()?;
        Ok(())
    }

    fn clear_all_caches(&mut self) -> Result<(), StoreError> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "DELETE FROM kv_cache WHERE server_id != ?1",
            params![META_SCOPE],
        )?;
        tx.execute("DELETE FROM cached_items", [])?;
        tx.execute("DELETE FROM cached_items_fts", [])?;
        tx.execute("DELETE FROM cached_details", [])?;
        tx.execute("DELETE FROM cached_children", [])?;
        tx.execute("DELETE FROM image_cache", [])?;
        tx.commit()?;
        if let Some(dir) = &self.images_dir
            && dir.exists()
        {
            drop(fs::remove_dir_all(dir));
        }
        Ok(())
    }

    fn cache_stats(&self) -> Result<CacheStats, StoreError> {
        let item_count: i64 =
            self.conn
                .query_row("SELECT COUNT(*) FROM cached_items", [], |r| r.get(0))?;
        let detail_count: i64 =
            self.conn
                .query_row("SELECT COUNT(*) FROM cached_details", [], |r| r.get(0))?;
        let (image_count, image_bytes): (i64, i64) = self.conn.query_row(
            "SELECT COUNT(*), COALESCE(SUM(bytes), 0) FROM image_cache",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        Ok(CacheStats {
            item_count: u64::try_from(item_count).unwrap_or(0),
            detail_count: u64::try_from(detail_count).unwrap_or(0),
            image_count: u64::try_from(image_count).unwrap_or(0),
            image_bytes: u64::try_from(image_bytes).unwrap_or(0),
        })
    }

    fn lookup_image_uri(&mut self, cache_key: &str) -> Result<Option<String>, StoreError> {
        let Some(images_dir) = self.images_dir.clone() else {
            return Ok(None);
        };
        let rel_path: Option<String> = {
            let mut stmt = self
                .conn
                .prepare_cached("SELECT rel_path FROM image_cache WHERE cache_key = ?1")?;
            stmt.query_row(params![cache_key], |r| r.get(0))
                .optional()?
        };
        let Some(rel_path) = rel_path else {
            return Ok(None);
        };
        let full_path = images_dir.join(&rel_path);
        if !full_path.is_file() {
            let mut del = self
                .conn
                .prepare_cached("DELETE FROM image_cache WHERE cache_key = ?1")?;
            del.execute(params![cache_key])?;
            return Ok(None);
        }
        let now = unix_now_ms();
        let mut touch = self
            .conn
            .prepare_cached("UPDATE image_cache SET last_used_at = ?1 WHERE cache_key = ?2")?;
        touch.execute(params![now, cache_key])?;
        Ok(Some(path_to_file_uri(&full_path)))
    }

    fn save_image_bytes(
        &mut self,
        cache_key: &str,
        ext: &str,
        bytes: &[u8],
        max_cache_bytes: u64,
    ) -> Result<Option<String>, StoreError> {
        let Some(images_dir) = self.images_dir.clone() else {
            return Ok(None);
        };
        let size = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        if size == 0 || size > max_cache_bytes {
            return Ok(None);
        }
        let created_dir = !images_dir.exists();
        fs::create_dir_all(&images_dir)
            .map_err(|err| StoreError::Backend(format!("mkdir {}: {err}", images_dir.display())))?;
        #[cfg(unix)]
        if created_dir {
            use std::os::unix::fs::PermissionsExt as _;
            fs::set_permissions(&images_dir, fs::Permissions::from_mode(0o700)).map_err(|err| {
                StoreError::Backend(format!("chmod {}: {err}", images_dir.display()))
            })?;
        }
        #[cfg(not(unix))]
        let _ = created_dir;

        let hash = fnv1a_hex(cache_key);
        let rel_path = format!("{hash}.{}", sanitize_ext(ext));
        let final_path = images_dir.join(&rel_path);
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp_path = images_dir.join(format!("{rel_path}.tmp.{}.{seq}", std::process::id()));

        let write_res = (|| -> Result<(), StoreError> {
            let mut opts = fs::OpenOptions::new();
            opts.create_new(true).write(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt as _;
                opts.mode(0o600);
            }
            let mut file = opts.open(&tmp_path).map_err(|err| {
                StoreError::Backend(format!("open {}: {err}", tmp_path.display()))
            })?;
            file.write_all(bytes).map_err(|err| {
                StoreError::Backend(format!("write {}: {err}", tmp_path.display()))
            })?;
            Ok(())
        })();
        if let Err(err) = write_res {
            drop(fs::remove_file(&tmp_path));
            return Err(err);
        }
        if let Err(err) = fs::rename(&tmp_path, &final_path) {
            drop(fs::remove_file(&tmp_path));
            return Err(StoreError::Backend(format!(
                "rename {}: {err}",
                final_path.display()
            )));
        }

        let now = unix_now_ms();
        let size_i64 = i64::try_from(size).unwrap_or(i64::MAX);
        {
            let mut stmt = self.conn.prepare_cached(
                "INSERT INTO image_cache (cache_key, rel_path, bytes, last_used_at)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(cache_key) DO UPDATE SET
                     rel_path = excluded.rel_path,
                     bytes = excluded.bytes,
                     last_used_at = excluded.last_used_at",
            )?;
            stmt.execute(params![cache_key, rel_path, size_i64, now])?;
        }
        self.evict_images_to_budget(&images_dir, max_cache_bytes)?;
        Ok(Some(path_to_file_uri(&final_path)))
    }

    fn save_scoped_json(
        &mut self,
        scope: &str,
        bucket: &str,
        payload_json: &str,
    ) -> Result<(), StoreError> {
        #[derive(serde::Serialize)]
        struct Entry<'a> {
            saved_at_ms: i64,
            payload: &'a str,
        }
        let entry = Entry {
            saved_at_ms: unix_now_ms(),
            payload: payload_json,
        };
        self.save_bucket(scope, bucket, &entry)
    }

    fn load_scoped_json(
        &self,
        scope: &str,
        bucket: &str,
        max_age_secs: Option<u64>,
    ) -> Result<Option<String>, StoreError> {
        #[derive(serde::Deserialize)]
        struct Entry {
            saved_at_ms: i64,
            payload: String,
        }
        let Some(entry): Option<Entry> = self.load_bucket_opt(scope, bucket)? else {
            return Ok(None);
        };
        if let Some(ttl_secs) = max_age_secs {
            let now = unix_now_ms();
            let age_ms = now.saturating_sub(entry.saved_at_ms);
            let ttl_ms = i64::try_from(ttl_secs.saturating_mul(1_000)).unwrap_or(i64::MAX);
            if age_ms > ttl_ms {
                return Ok(None);
            }
        }
        Ok(Some(entry.payload))
    }

    fn save_active_session(&mut self, session: Option<&SessionSummary>) -> Result<(), StoreError> {
        if let Some(summary) = session {
            self.save_bucket(META_SCOPE, "active_session", summary)
        } else {
            let mut stmt = self
                .conn
                .prepare_cached("DELETE FROM kv_cache WHERE server_id = ?1 AND bucket = ?2")?;
            stmt.execute(params![META_SCOPE, "active_session"])?;
            Ok(())
        }
    }

    fn load_active_session(&self) -> Result<Option<SessionSummary>, StoreError> {
        self.load_bucket_opt(META_SCOPE, "active_session")
    }

    fn upsert_account(&mut self, account: AccountProfile) -> Result<(), StoreError> {
        let key = account.vault_key();
        let json = serde_json::to_string(&account)?;
        let mut stmt = self.conn.prepare_cached(
            "INSERT INTO accounts (account_key, payload_json)
             VALUES (?1, ?2)
             ON CONFLICT(account_key) DO UPDATE SET payload_json = excluded.payload_json",
        )?;
        stmt.execute(params![key, json])?;
        Ok(())
    }

    fn list_accounts(&self) -> Result<Vec<AccountProfile>, StoreError> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT payload_json FROM accounts ORDER BY account_key ASC")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        let mut out = Vec::new();
        for item in rows {
            let json = item?;
            let account: AccountProfile = serde_json::from_str(&json)?;
            out.push(account);
        }
        Ok(out)
    }

    fn remove_account(&mut self, server_id: &ServerId, user_id: &UserId) -> Result<(), StoreError> {
        let key = finsh_core::account_vault_key(server_id, user_id);
        let mut stmt = self
            .conn
            .prepare_cached("DELETE FROM accounts WHERE account_key = ?1")?;
        stmt.execute(params![key])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use finsh_core::{LibraryKind, MediaKind};

    use super::*;

    fn sample_item(id: &str, title: &str, subtitle: Option<&str>) -> MediaItem {
        MediaItem {
            id: ItemId(id.to_owned()),
            title: title.to_owned(),
            subtitle: subtitle.map(ToOwned::to_owned),
            kind: MediaKind::Movie,
            runtime_ms: Some(7_200_000),
            resume_ms: 0,
            played: false,
            is_favorite: false,
            primary_image_tag: Some("tag-1".to_owned()),
            backdrop_image_tag: None,
            year: Some(2024),
            overview: None,
            season_number: None,
            episode_number: None,
            series_id: None,
            unplayed_count: None,
        }
    }

    #[test]
    fn sqlite_store_roundtrips_servers_and_views_isolated_per_user() {
        let mut store = SqliteStore::open_in_memory().expect("in-memory sqlite");
        let server = ServerProfile::new("srv-1", "Home", "https://jf.local").expect("valid");
        let alice = UserId("u-alice".to_owned());
        let bob = UserId("u-bob".to_owned());
        store.upsert_server(server.clone()).expect("upsert");

        let servers = store.list_servers().expect("list");
        assert_eq!(servers, vec![server.clone()]);

        let views = vec![LibraryView {
            id: ItemId("lib-1".to_owned()),
            name: "Movies".to_owned(),
            kind: LibraryKind::Movies,
        }];
        store
            .save_library_views(&server.id, &alice, &views)
            .expect("save views");
        assert_eq!(
            store
                .load_library_views(&server.id, &alice)
                .expect("load views"),
            views
        );
        assert_eq!(
            store
                .load_library_views(&server.id, &bob)
                .expect("bob views"),
            Vec::new()
        );
    }

    #[test]
    fn sqlite_fts5_search_and_user_data_patch_work_per_user() {
        let mut store = SqliteStore::open_in_memory().expect("in-memory sqlite");
        let server = ServerProfile::new("srv-1", "Home", "https://jf.local").expect("valid");
        let alice = UserId("u-alice".to_owned());
        let bob = UserId("u-bob".to_owned());

        let hub = HomeHub {
            libraries: vec![],
            continue_watching: vec![sample_item("m-1", "Dune: Part Two", Some("2024"))],
            next_up: vec![sample_item("e-1", "Severance", Some("S01E01"))],
            recently_added: vec![],
            latest_by_library: vec![],
        };
        store
            .save_home_hub(&server.id, &alice, &hub)
            .expect("save hub");

        let hits = store
            .search_cached_items(&server.id, &alice, "dun", 10)
            .expect("search");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, ItemId("m-1".to_owned()));
        assert_eq!(
            store
                .search_cached_items(&server.id, &bob, "dun", 10)
                .expect("bob search"),
            Vec::new()
        );

        store
            .update_cached_user_data(
                &server.id,
                &alice,
                &ItemId("m-1".to_owned()),
                CachedUserDataPatch {
                    played: Some(true),
                    is_favorite: Some(true),
                    resume_ms: None,
                },
            )
            .expect("patch");
        let loaded = store
            .load_home_hub(&server.id, &alice)
            .expect("load hub")
            .expect("present");
        assert!(loaded.continue_watching[0].played);
        assert!(loaded.continue_watching[0].is_favorite);
    }

    #[test]
    fn sqlite_image_cache_evicts_lru_over_budget() {
        let dir = std::env::temp_dir().join(format!(
            "finsh-store-img-test-{}-{}",
            std::process::id(),
            unix_now_ms()
        ));
        let db_path = dir.join("cache.db");
        let mut store = SqliteStore::open(&db_path).expect("open");

        let u1 = store
            .save_image_bytes("k1", "png", &[1_u8; 64], 150)
            .expect("save k1");
        assert!(u1.is_some());
        std::thread::sleep(std::time::Duration::from_millis(2));
        let u2 = store
            .save_image_bytes("k2", "jpg", &[2_u8; 64], 150)
            .expect("save k2");
        assert!(u2.is_some());
        // Touch k1 so k2 becomes LRU.
        std::thread::sleep(std::time::Duration::from_millis(2));
        assert!(store.lookup_image_uri("k1").expect("lookup k1").is_some());
        std::thread::sleep(std::time::Duration::from_millis(2));
        // Inserting k3 (64 bytes) pushes total to 192 > 150, evicting k2.
        let u3 = store
            .save_image_bytes("k3", "webp", &[3_u8; 64], 150)
            .expect("save k3");
        assert!(u3.is_some());

        assert!(store.lookup_image_uri("k1").expect("k1 kept").is_some());
        assert!(store.lookup_image_uri("k2").expect("k2 evicted").is_none());
        assert!(store.lookup_image_uri("k3").expect("k3 kept").is_some());

        let stats = store.cache_stats().expect("stats");
        assert_eq!(stats.image_count, 2);
        assert_eq!(stats.image_bytes, 128);

        store.clear_all_caches().expect("clear");
        let after = store.cache_stats().expect("stats after clear");
        assert_eq!(after.image_count, 0);
        assert_eq!(after.image_bytes, 0);

        drop(fs::remove_dir_all(&dir));
    }
}
