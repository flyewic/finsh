//! WAL-mode SQLite implementation of [`CacheStore`] for native platforms.

use std::fs;
use std::path::Path;

use finsh_core::{
    AccountProfile, LibraryView, MediaItem, ServerId, ServerProfile, SessionSummary, UserId,
};
use rusqlite::{Connection, OptionalExtension as _, params};

use crate::{CacheStore, StoreError};

/// SQLite-backed [`CacheStore`] using WAL journaling.
#[derive(Debug)]
pub struct SqliteStore {
    conn: Connection,
}

impl SqliteStore {
    /// Opens or creates a SQLite cache database at `path`.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] if the database cannot be opened or initialized.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, StoreError> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|err| StoreError::Backend(format!("mkdir {}: {err}", parent.display())))?;
        }
        let conn = Connection::open(path).map_err(|err| StoreError::Backend(err.to_string()))?;
        Self::init(conn)
    }

    /// Opens an in-memory SQLite database for deterministic tests.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] if schema initialization fails.
    pub fn open_in_memory() -> Result<Self, StoreError> {
        let conn =
            Connection::open_in_memory().map_err(|err| StoreError::Backend(err.to_string()))?;
        Self::init(conn)
    }

    fn init(conn: Connection) -> Result<Self, StoreError> {
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA temp_store = MEMORY;
             PRAGMA cache_size = -16384;
             PRAGMA busy_timeout = 5000;
             PRAGMA foreign_keys = ON;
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
             );",
        )
        .map_err(|err| StoreError::Backend(err.to_string()))?;
        Ok(Self { conn })
    }

    fn save_bucket<T: serde::Serialize + ?Sized>(
        &mut self,
        server_id: &ServerId,
        bucket: &str,
        value: &T,
    ) -> Result<(), StoreError> {
        let json =
            serde_json::to_string(value).map_err(|err| StoreError::Backend(err.to_string()))?;
        let mut stmt = self
            .conn
            .prepare_cached(
                "INSERT INTO kv_cache (server_id, bucket, payload_json)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(server_id, bucket) DO UPDATE SET payload_json = excluded.payload_json",
            )
            .map_err(|err| StoreError::Backend(err.to_string()))?;
        stmt.execute(params![&server_id.0, bucket, json])
            .map_err(|err| StoreError::Backend(err.to_string()))?;
        Ok(())
    }

    fn load_bucket_opt<T: serde::de::DeserializeOwned>(
        &self,
        server_id: &ServerId,
        bucket: &str,
    ) -> Result<Option<T>, StoreError> {
        let mut stmt = self
            .conn
            .prepare_cached(
                "SELECT payload_json FROM kv_cache WHERE server_id = ?1 AND bucket = ?2",
            )
            .map_err(|err| StoreError::Backend(err.to_string()))?;
        let row: Option<String> = stmt
            .query_row(params![&server_id.0, bucket], |r| r.get(0))
            .optional()
            .map_err(|err| StoreError::Backend(err.to_string()))?;
        row.map(|json| {
            serde_json::from_str(&json).map_err(|err| StoreError::Backend(err.to_string()))
        })
        .transpose()
    }

    fn load_bucket<T: serde::de::DeserializeOwned + Default>(
        &self,
        server_id: &ServerId,
        bucket: &str,
    ) -> Result<T, StoreError> {
        Ok(self.load_bucket_opt(server_id, bucket)?.unwrap_or_default())
    }
}

impl CacheStore for SqliteStore {
    fn upsert_server(&mut self, server: ServerProfile) -> Result<(), StoreError> {
        let mut stmt = self
            .conn
            .prepare_cached(
                "INSERT INTO servers (id, name, base_url)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(id) DO UPDATE SET name = excluded.name, base_url = excluded.base_url",
            )
            .map_err(|err| StoreError::Backend(err.to_string()))?;
        stmt.execute(params![server.id.0, server.name, server.base_url])
            .map_err(|err| StoreError::Backend(err.to_string()))?;
        Ok(())
    }

    fn list_servers(&self) -> Result<Vec<ServerProfile>, StoreError> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT id, name, base_url FROM servers ORDER BY name ASC")
            .map_err(|err| StoreError::Backend(err.to_string()))?;
        let rows = stmt
            .query_map([], |row| {
                Ok(ServerProfile {
                    id: ServerId(row.get(0)?),
                    name: row.get(1)?,
                    base_url: row.get(2)?,
                })
            })
            .map_err(|err| StoreError::Backend(err.to_string()))?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item.map_err(|err| StoreError::Backend(err.to_string()))?);
        }
        Ok(out)
    }

    fn save_library_views(
        &mut self,
        server_id: &ServerId,
        views: &[LibraryView],
    ) -> Result<(), StoreError> {
        self.save_bucket(server_id, "library_views", views)
    }

    fn load_library_views(&self, server_id: &ServerId) -> Result<Vec<LibraryView>, StoreError> {
        self.load_bucket(server_id, "library_views")
    }

    fn save_resume_items(
        &mut self,
        server_id: &ServerId,
        items: &[MediaItem],
    ) -> Result<(), StoreError> {
        self.save_bucket(server_id, "resume_items", items)
    }

    fn load_resume_items(&self, server_id: &ServerId) -> Result<Vec<MediaItem>, StoreError> {
        self.load_bucket(server_id, "resume_items")
    }

    fn save_active_session(&mut self, session: Option<&SessionSummary>) -> Result<(), StoreError> {
        let meta_server = ServerId("__meta__".to_owned());
        if let Some(summary) = session {
            self.save_bucket(&meta_server, "active_session", summary)
        } else {
            let mut stmt = self
                .conn
                .prepare_cached("DELETE FROM kv_cache WHERE server_id = ?1 AND bucket = ?2")
                .map_err(|err| StoreError::Backend(err.to_string()))?;
            stmt.execute(params![&meta_server.0, "active_session"])
                .map_err(|err| StoreError::Backend(err.to_string()))?;
            Ok(())
        }
    }

    fn load_active_session(&self) -> Result<Option<SessionSummary>, StoreError> {
        self.load_bucket_opt(&ServerId("__meta__".to_owned()), "active_session")
    }

    fn upsert_account(&mut self, account: AccountProfile) -> Result<(), StoreError> {
        let key = account.vault_key();
        let json =
            serde_json::to_string(&account).map_err(|err| StoreError::Backend(err.to_string()))?;
        let mut stmt = self
            .conn
            .prepare_cached(
                "INSERT INTO accounts (account_key, payload_json)
                 VALUES (?1, ?2)
                 ON CONFLICT(account_key) DO UPDATE SET payload_json = excluded.payload_json",
            )
            .map_err(|err| StoreError::Backend(err.to_string()))?;
        stmt.execute(params![key, json])
            .map_err(|err| StoreError::Backend(err.to_string()))?;
        Ok(())
    }

    fn list_accounts(&self) -> Result<Vec<AccountProfile>, StoreError> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT payload_json FROM accounts ORDER BY account_key ASC")
            .map_err(|err| StoreError::Backend(err.to_string()))?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|err| StoreError::Backend(err.to_string()))?;
        let mut out = Vec::new();
        for item in rows {
            let json = item.map_err(|err| StoreError::Backend(err.to_string()))?;
            let account: AccountProfile =
                serde_json::from_str(&json).map_err(|err| StoreError::Backend(err.to_string()))?;
            out.push(account);
        }
        Ok(out)
    }

    fn remove_account(&mut self, server_id: &ServerId, user_id: &UserId) -> Result<(), StoreError> {
        let key = finsh_core::account_vault_key(server_id, user_id);
        let mut stmt = self
            .conn
            .prepare_cached("DELETE FROM accounts WHERE account_key = ?1")
            .map_err(|err| StoreError::Backend(err.to_string()))?;
        stmt.execute(params![key])
            .map_err(|err| StoreError::Backend(err.to_string()))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use finsh_core::{ItemId, LibraryKind};

    use super::*;

    #[test]
    fn sqlite_store_roundtrips_servers_and_views() {
        let mut store = SqliteStore::open_in_memory().expect("in-memory sqlite");
        let server = ServerProfile::new("srv-1", "Home", "https://jf.local").expect("valid");
        store.upsert_server(server.clone()).expect("upsert");

        let servers = store.list_servers().expect("list");
        assert_eq!(servers, vec![server.clone()]);

        let views = vec![LibraryView {
            id: ItemId("lib-1".to_owned()),
            name: "Movies".to_owned(),
            kind: LibraryKind::Movies,
        }];
        store
            .save_library_views(&server.id, &views)
            .expect("save views");
        assert_eq!(
            store.load_library_views(&server.id).expect("load views"),
            views
        );
    }
}
