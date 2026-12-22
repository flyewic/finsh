//! Encrypted secret vault for Finsh (`$XDG_DATA_HOME/finsh/vault.enc`).
//!
//! Seals Jellyfin tokens, Seerr credentials (`connect.sid` / API keys), and external
//! ratings API keys using XChaCha20-Poly1305 AEAD. The 256-bit master key is resolved from
//! `$FINSH_VAULT_KEY`, the OS keyring (`secret-tool` on Linux, `security` on macOS), or a
//! `0600`-permissioned sibling `vault.key` file fallback. Secret values and master keys are
//! zeroized on drop and redacted from `Debug` output.

use std::collections::BTreeMap;
use std::fmt;
#[cfg(not(target_arch = "wasm32"))]
use std::fs;
#[cfg(not(target_arch = "wasm32"))]
use std::path::{Path, PathBuf};
#[cfg(all(unix, not(target_arch = "wasm32")))]
use std::process::{Command, Stdio};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::atomic::{AtomicU64, Ordering};

#[cfg(not(target_arch = "wasm32"))]
use base64::Engine as _;
#[cfg(not(target_arch = "wasm32"))]
use base64::engine::general_purpose::STANDARD as BASE64;
#[cfg(not(target_arch = "wasm32"))]
use chacha20poly1305::aead::{Aead as _, KeyInit as _, OsRng, Payload, rand_core::RngCore as _};
#[cfg(not(target_arch = "wasm32"))]
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use zeroize::Zeroize as _;

#[cfg(not(target_arch = "wasm32"))]
const VAULT_MAGIC: &[u8; 5] = b"FNSH1";
#[cfg(not(target_arch = "wasm32"))]
const KEY_LEN: usize = 32;
#[cfg(not(target_arch = "wasm32"))]
const NONCE_LEN: usize = 24;
#[cfg(not(target_arch = "wasm32"))]
const VAULT_AAD: &[u8] = b"finsh secrets vault v1";
#[cfg(not(target_arch = "wasm32"))]
static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Maximum accepted secret value length in bytes (16 KiB).
pub const MAX_SECRET_LEN: usize = 16 * 1024;

/// Errors returned by secret vault backends.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum VaultError {
    /// Invalid secret key or value.
    #[error("invalid secret input: {0}")]
    InvalidInput(String),
    /// Invalid or missing master key.
    #[error("invalid vault master key: {0}")]
    InvalidKey(String),
    /// AEAD encryption or authentication failed (wrong key, wrong AAD, or tampered file).
    #[error("vault cryptography error: {0}")]
    Crypto(String),
    /// Underlying storage backend failed.
    #[error("vault storage error: {0}")]
    Backend(String),
}

/// Secret string wrapper whose [`fmt::Debug`] always prints `"[REDACTED]"` and
/// whose buffer is zeroized on drop.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SecretValue(String);

impl SecretValue {
    /// Wraps a raw secret string.
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// Exposes the raw secret string (only call at the final injection boundary).
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// Returns a masked preview revealing at most the last 4 characters when long enough.
    pub fn masked_preview(&self) -> String {
        if self.0.chars().take(16).count() < 16 {
            return "••••".to_owned();
        }
        let mut tail_rev = ['\0'; 4];
        for (slot, ch) in tail_rev.iter_mut().zip(self.0.chars().rev()) {
            *slot = ch;
        }
        let mut out = String::with_capacity("••••".len() + 16);
        out.push_str("••••");
        for ch in tail_rev.into_iter().rev() {
            out.push(ch);
        }
        out
    }
}

impl fmt::Debug for SecretValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}

impl Drop for SecretValue {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

/// Platform-agnostic secret storage contract for server tokens and API keys.
pub trait SecretVault {
    /// Stores or replaces a secret under `key`.
    ///
    /// # Errors
    ///
    /// Returns [`VaultError`] if validation, encryption, or persistence fails.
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
#[derive(Default, Clone)]
pub struct MemoryVault {
    entries: BTreeMap<String, SecretValue>,
}

impl fmt::Debug for MemoryVault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MemoryVault")
            .field("entry_count", &self.entries.len())
            .finish()
    }
}

impl MemoryVault {
    /// Creates an empty in-memory vault.
    pub fn new() -> Self {
        Self::default()
    }
}

impl SecretVault for MemoryVault {
    fn put(&mut self, key: &str, secret: &str) -> Result<(), VaultError> {
        validate_entry(key, secret)?;
        self.entries
            .insert(key.to_owned(), SecretValue::new(secret));
        Ok(())
    }

    fn get(&self, key: &str) -> Result<Option<String>, VaultError> {
        Ok(self.entries.get(key).map(|v| v.expose().to_owned()))
    }

    fn delete(&mut self, key: &str) -> Result<(), VaultError> {
        self.entries.remove(key);
        Ok(())
    }
}

#[derive(Default, Serialize, Deserialize)]
struct VaultPayload {
    entries: BTreeMap<String, SecretValue>,
}

/// XChaCha20-Poly1305 AEAD encrypted file-backed [`SecretVault`] for native targets.
#[cfg(not(target_arch = "wasm32"))]
pub struct EncryptedVault {
    path: PathBuf,
    key: [u8; KEY_LEN],
    payload: VaultPayload,
}

#[cfg(not(target_arch = "wasm32"))]
impl fmt::Debug for EncryptedVault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EncryptedVault")
            .field("path", &self.path)
            .field("key", &"[REDACTED]")
            .field("entry_count", &self.payload.entries.len())
            .finish()
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for EncryptedVault {
    fn drop(&mut self) {
        self.key.zeroize();
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl EncryptedVault {
    /// Opens or initializes an encrypted vault at `path` (e.g. `vault.enc`), resolving the
    /// master key from `$FINSH_VAULT_KEY`, OS keyring, or a `0600` sibling `vault.key` file.
    ///
    /// # Errors
    ///
    /// Returns [`VaultError`] if the master key cannot be resolved or `path` cannot be decrypted.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, VaultError> {
        Self::open_inner(path.as_ref(), KeyringMode::Enabled)
    }

    /// Opens or initializes an encrypted vault at `path`, resolving the master key from
    /// `$FINSH_VAULT_KEY` or a `0600` sibling `vault.key` file without accessing the OS keyring.
    ///
    /// # Errors
    ///
    /// Returns [`VaultError`] if the master key cannot be resolved or `path` cannot be decrypted.
    pub fn open_with_file_key(path: impl AsRef<Path>) -> Result<Self, VaultError> {
        Self::open_inner(path.as_ref(), KeyringMode::Disabled)
    }

    fn open_inner(path: &Path, keyring: KeyringMode) -> Result<Self, VaultError> {
        let existing_bytes = read_if_exists(path)?;
        let key_path = path.with_extension("key");
        let init = if existing_bytes.is_some() {
            KeyInitMode::RequireExisting
        } else {
            KeyInitMode::CreateIfMissing
        };
        let key = load_or_create_master_key(&key_path, init, keyring)?;
        let payload = match existing_bytes {
            Some(bytes) => decrypt_payload(&key, &bytes)?,
            None => VaultPayload::default(),
        };
        Ok(Self {
            path: path.to_path_buf(),
            key,
            payload,
        })
    }

    /// Opens or initializes an encrypted vault at `path` using an explicit 32-byte master key.
    ///
    /// # Errors
    ///
    /// Returns [`VaultError`] on I/O or AEAD decryption failure.
    pub fn open_with_key(path: impl AsRef<Path>, key: [u8; KEY_LEN]) -> Result<Self, VaultError> {
        let path = path.as_ref().to_path_buf();
        let payload = match read_if_exists(&path)? {
            Some(bytes) => decrypt_payload(&key, &bytes)?,
            None => VaultPayload::default(),
        };
        Ok(Self { path, key, payload })
    }

    /// Imports entries from a legacy plaintext `vault.json` if present, persists them into
    /// `vault.enc`, and deletes the legacy file.
    ///
    /// # Errors
    ///
    /// Returns [`VaultError`] if migration or persistence fails.
    pub fn migrate_legacy_json(&mut self, legacy_path: &Path) -> Result<usize, VaultError> {
        if !legacy_path.exists() {
            return Ok(0);
        }
        let mut raw = fs::read_to_string(legacy_path)
            .map_err(|err| VaultError::Backend(format!("read {}: {err}", legacy_path.display())))?;
        let parsed = serde_json::from_str::<BTreeMap<String, String>>(&raw)
            .map_err(|err| VaultError::Backend(format!("parse {}: {err}", legacy_path.display())));
        raw.zeroize();
        let map = parsed?;
        let mut migrated = 0_usize;
        for (k, mut v) in map {
            if validate_entry(&k, &v).is_ok() {
                if let std::collections::btree_map::Entry::Vacant(slot) =
                    self.payload.entries.entry(k)
                {
                    slot.insert(SecretValue::new(v));
                    migrated += 1;
                } else {
                    v.zeroize();
                }
            } else {
                v.zeroize();
            }
        }
        if migrated > 0 {
            self.persist()?;
        }
        match fs::remove_file(legacy_path) {
            Ok(()) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => {
                return Err(VaultError::Backend(format!(
                    "remove {}: {err}",
                    legacy_path.display()
                )));
            }
        }
        Ok(migrated)
    }

    /// Seals one secret blob with this vault's master key using `name` as AEAD associated data.
    ///
    /// # Errors
    ///
    /// Returns [`VaultError::Crypto`] if sealing fails.
    pub fn seal_named(&self, name: &str, plaintext: &[u8]) -> Result<Vec<u8>, VaultError> {
        seal_with_aad(&self.key, name.as_bytes(), plaintext)
    }

    /// Opens a blob sealed by [`Self::seal_named`] for the exact same `name`.
    ///
    /// # Errors
    ///
    /// Returns [`VaultError::Crypto`] if the key, name (AAD), or ciphertext does not match.
    pub fn open_named(&self, name: &str, sealed: &[u8]) -> Result<Vec<u8>, VaultError> {
        open_with_aad(&self.key, name.as_bytes(), sealed)
    }

    fn persist(&self) -> Result<(), VaultError> {
        let sealed = encrypt_payload(&self.key, &self.payload)?;
        write_atomic_secure(&self.path, &sealed)
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl SecretVault for EncryptedVault {
    fn put(&mut self, key: &str, secret: &str) -> Result<(), VaultError> {
        validate_entry(key, secret)?;
        let prev = self
            .payload
            .entries
            .insert(key.to_owned(), SecretValue::new(secret));
        if let Err(err) = self.persist() {
            match prev {
                Some(old) => {
                    self.payload.entries.insert(key.to_owned(), old);
                }
                None => {
                    self.payload.entries.remove(key);
                }
            }
            return Err(err);
        }
        Ok(())
    }

    fn get(&self, key: &str) -> Result<Option<String>, VaultError> {
        Ok(self.payload.entries.get(key).map(|v| v.expose().to_owned()))
    }

    fn delete(&mut self, key: &str) -> Result<(), VaultError> {
        if let Some(prev) = self.payload.entries.remove(key)
            && let Err(err) = self.persist()
        {
            self.payload.entries.insert(key.to_owned(), prev);
            return Err(err);
        }
        Ok(())
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn read_if_exists(path: &Path) -> Result<Option<Vec<u8>>, VaultError> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(VaultError::Backend(format!(
            "read {}: {err}",
            path.display()
        ))),
    }
}

fn validate_entry(key: &str, secret: &str) -> Result<(), VaultError> {
    if key.trim().is_empty() {
        return Err(VaultError::InvalidInput(
            "secret key cannot be empty".to_owned(),
        ));
    }
    if secret.len() > MAX_SECRET_LEN {
        return Err(VaultError::InvalidInput(format!(
            "secret exceeds maximum length of {MAX_SECRET_LEN} bytes"
        )));
    }
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
fn seal_with_aad(key: &[u8; KEY_LEN], aad: &[u8], plaintext: &[u8]) -> Result<Vec<u8>, VaultError> {
    let cipher = XChaCha20Poly1305::new(key.into());
    let mut nonce_bytes = [0_u8; NONCE_LEN];
    OsRng.fill_bytes(&mut nonce_bytes);
    let nonce = XNonce::from_slice(&nonce_bytes);
    let ciphertext = cipher
        .encrypt(
            nonce,
            Payload {
                msg: plaintext,
                aad,
            },
        )
        .map_err(|_err| VaultError::Crypto("failed to seal payload".to_owned()))?;
    let mut out = Vec::with_capacity(NONCE_LEN + ciphertext.len());
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&ciphertext);
    Ok(out)
}

#[cfg(not(target_arch = "wasm32"))]
fn open_with_aad(key: &[u8; KEY_LEN], aad: &[u8], sealed: &[u8]) -> Result<Vec<u8>, VaultError> {
    let Some((nonce_bytes, ciphertext)) = sealed.split_at_checked(NONCE_LEN) else {
        return Err(VaultError::Crypto("sealed payload is truncated".to_owned()));
    };
    let cipher = XChaCha20Poly1305::new(key.into());
    let nonce = XNonce::from_slice(nonce_bytes);
    cipher
        .decrypt(
            nonce,
            Payload {
                msg: ciphertext,
                aad,
            },
        )
        .map_err(|_err| {
            VaultError::Crypto(
                "vault authentication failed (wrong key, wrong AAD, or tampered file)".to_owned(),
            )
        })
}

#[cfg(not(target_arch = "wasm32"))]
fn encrypt_payload(key: &[u8; KEY_LEN], payload: &VaultPayload) -> Result<Vec<u8>, VaultError> {
    let mut plaintext = serde_json::to_vec(payload)
        .map_err(|err| VaultError::Backend(format!("serialize vault: {err}")))?;
    let sealed = seal_with_aad(key, VAULT_AAD, &plaintext);
    plaintext.zeroize();
    let sealed = sealed?;
    let mut out = Vec::with_capacity(VAULT_MAGIC.len() + sealed.len());
    out.extend_from_slice(VAULT_MAGIC);
    out.extend_from_slice(&sealed);
    Ok(out)
}

#[cfg(not(target_arch = "wasm32"))]
fn decrypt_payload(key: &[u8; KEY_LEN], bytes: &[u8]) -> Result<VaultPayload, VaultError> {
    let Some((header, rest)) = bytes.split_at_checked(VAULT_MAGIC.len()) else {
        return Err(VaultError::Crypto("vault file is truncated".to_owned()));
    };
    if header != VAULT_MAGIC {
        return Err(VaultError::Crypto(
            "unrecognized vault file header".to_owned(),
        ));
    }
    let mut plaintext = open_with_aad(key, VAULT_AAD, rest)?;
    let parsed = serde_json::from_slice(&plaintext)
        .map_err(|err| VaultError::Backend(format!("parse decrypted vault: {err}")));
    plaintext.zeroize();
    parsed
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, PartialEq, Eq)]
enum KeyInitMode {
    CreateIfMissing,
    RequireExisting,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, PartialEq, Eq)]
enum KeyringMode {
    Enabled,
    Disabled,
}

#[cfg(not(target_arch = "wasm32"))]
fn load_or_create_master_key(
    key_path: &Path,
    init: KeyInitMode,
    keyring: KeyringMode,
) -> Result<[u8; KEY_LEN], VaultError> {
    if let Ok(mut env_val) = std::env::var("FINSH_VAULT_KEY") {
        let trimmed = env_val.trim();
        if !trimmed.is_empty() {
            let res = decode_key_str(trimmed);
            env_val.zeroize();
            return res;
        }
        env_val.zeroize();
    }
    if keyring == KeyringMode::Enabled
        && let Some(keyring_key) = try_keyring_lookup()
    {
        return Ok(keyring_key);
    }
    if key_path.exists() {
        let mut raw = fs::read_to_string(key_path)
            .map_err(|err| VaultError::Backend(format!("read {}: {err}", key_path.display())))?;
        let res = decode_key_str(raw.trim());
        raw.zeroize();
        return res;
    }
    if init == KeyInitMode::RequireExisting {
        return Err(VaultError::InvalidKey(format!(
            "vault exists but master key could not be loaded from FINSH_VAULT_KEY, keyring, or {}",
            key_path.display()
        )));
    }

    let mut key = [0_u8; KEY_LEN];
    OsRng.fill_bytes(&mut key);
    let mut encoded = encode_hex(&key);
    if keyring == KeyringMode::Enabled && try_keyring_store(&encoded) {
        encoded.zeroize();
        return Ok(key);
    }
    let write_res = write_atomic_secure(key_path, encoded.as_bytes());
    encoded.zeroize();
    write_res?;
    Ok(key)
}

/// Accepts either 64 hex digits or standard base64 encoding 32 key bytes.
#[cfg(not(target_arch = "wasm32"))]
fn decode_key_str(encoded: &str) -> Result<[u8; KEY_LEN], VaultError> {
    if encoded.len() == KEY_LEN * 2
        && let Some(key) = decode_hex_key(encoded)
    {
        return Ok(key);
    }
    let mut raw = BASE64
        .decode(encoded)
        .map_err(|err| VaultError::InvalidKey(format!("expected 64 hex or base64 key: {err}")))?;
    if raw.len() != KEY_LEN {
        raw.zeroize();
        return Err(VaultError::InvalidKey(format!(
            "expected {KEY_LEN} key bytes"
        )));
    }
    let mut key = [0_u8; KEY_LEN];
    key.copy_from_slice(&raw);
    raw.zeroize();
    Ok(key)
}

#[cfg(not(target_arch = "wasm32"))]
fn encode_hex(bytes: &[u8]) -> String {
    let digit = |nibble: u8| char::from_digit(u32::from(nibble), 16).unwrap_or('0');
    let mut hex = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        hex.push(digit(byte >> 4));
        hex.push(digit(byte & 0x0f));
    }
    hex
}

#[cfg(not(target_arch = "wasm32"))]
fn decode_hex_key(hex: &str) -> Option<[u8; KEY_LEN]> {
    let (pairs, rest) = hex.as_bytes().as_chunks::<2>();
    if !rest.is_empty() || pairs.len() != KEY_LEN {
        return None;
    }
    let mut out = [0_u8; KEY_LEN];
    for (slot, [hi, lo]) in out.iter_mut().zip(pairs.iter()) {
        let hi_val = char::from(*hi).to_digit(16)?;
        let lo_val = char::from(*lo).to_digit(16)?;
        *slot = u8::try_from((hi_val << 4) | lo_val).ok()?;
    }
    Some(out)
}

#[cfg(all(target_os = "linux", not(target_arch = "wasm32")))]
fn try_keyring_lookup() -> Option<[u8; KEY_LEN]> {
    if std::env::var_os("FINSH_NO_KEYRING").is_some() {
        return None;
    }
    let output = Command::new("secret-tool")
        .args(["lookup", "application", "finsh", "type", "vault-master-key"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let mut text = String::from_utf8(output.stdout).ok()?;
    let key = decode_key_str(text.trim()).ok();
    text.zeroize();
    key
}

#[cfg(all(target_os = "linux", not(target_arch = "wasm32")))]
fn try_keyring_store(encoded_key: &str) -> bool {
    use std::io::Write as _;

    if std::env::var_os("FINSH_NO_KEYRING").is_some() {
        return false;
    }
    let Ok(mut child) = Command::new("secret-tool")
        .args([
            "store",
            "--label=Finsh Vault Master Key",
            "application",
            "finsh",
            "type",
            "vault-master-key",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    if let Some(mut stdin) = child.stdin.take()
        && stdin.write_all(encoded_key.as_bytes()).is_err()
    {
        drop(stdin);
        drop(child.kill());
        drop(child.wait());
        return false;
    }
    child.wait().is_ok_and(|s| s.success())
}

#[cfg(all(target_os = "macos", not(target_arch = "wasm32")))]
fn try_keyring_lookup() -> Option<[u8; KEY_LEN]> {
    if std::env::var_os("FINSH_NO_KEYRING").is_some() {
        return None;
    }
    let output = Command::new("security")
        .args([
            "find-generic-password",
            "-s",
            "dev.finsh.app",
            "-a",
            "vault-master-key",
            "-w",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let mut text = String::from_utf8(output.stdout).ok()?;
    let key = decode_key_str(text.trim()).ok();
    text.zeroize();
    key
}

#[cfg(all(target_os = "macos", not(target_arch = "wasm32")))]
fn try_keyring_store(encoded_key: &str) -> bool {
    use std::io::Write as _;

    if std::env::var_os("FINSH_NO_KEYRING").is_some() {
        return false;
    }
    let Ok(mut child) = Command::new("security")
        .arg("-i")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    if let Some(mut stdin) = child.stdin.take() {
        let mut cmd = format!(
            "add-generic-password -U -s dev.finsh.app -a vault-master-key -w {encoded_key}\n"
        );
        let write_res = stdin.write_all(cmd.as_bytes());
        cmd.zeroize();
        if write_res.is_err() {
            drop(stdin);
            drop(child.kill());
            drop(child.wait());
            return false;
        }
    }
    child.wait().is_ok_and(|s| s.success())
}

#[cfg(all(
    not(target_os = "linux"),
    not(target_os = "macos"),
    not(target_arch = "wasm32")
))]
fn try_keyring_lookup() -> Option<[u8; KEY_LEN]> {
    None
}

#[cfg(all(
    not(target_os = "linux"),
    not(target_os = "macos"),
    not(target_arch = "wasm32")
))]
fn try_keyring_store(_encoded_key: &str) -> bool {
    false
}

#[cfg(not(target_arch = "wasm32"))]
fn write_atomic_secure(path: &Path, bytes: &[u8]) -> Result<(), VaultError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| VaultError::Backend(format!("mkdir {}: {err}", parent.display())))?;
    }
    let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("vault");
    let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_file_name(format!("{file_name}.tmp.{}.{seq}", std::process::id()));
    write_restricted(&tmp, bytes)?;
    if let Err(err) = fs::rename(&tmp, path) {
        drop(fs::remove_file(&tmp));
        return Err(VaultError::Backend(format!(
            "rename {}: {err}",
            path.display()
        )));
    }
    Ok(())
}

#[cfg(all(unix, not(target_arch = "wasm32")))]
fn write_restricted(path: &Path, bytes: &[u8]) -> Result<(), VaultError> {
    use std::io::Write as _;
    use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};

    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(path)
        .map_err(|err| VaultError::Backend(format!("open {}: {err}", path.display())))?;
    let res = (|| {
        file.set_permissions(fs::Permissions::from_mode(0o600))
            .map_err(|err| VaultError::Backend(format!("chmod {}: {err}", path.display())))?;
        file.write_all(bytes)
            .map_err(|err| VaultError::Backend(format!("write {}: {err}", path.display())))?;
        file.sync_all()
            .map_err(|err| VaultError::Backend(format!("sync {}: {err}", path.display())))
    })();
    if res.is_err() {
        drop(file);
        drop(fs::remove_file(path));
    }
    res
}

#[cfg(all(not(unix), not(target_arch = "wasm32")))]
fn write_restricted(path: &Path, bytes: &[u8]) -> Result<(), VaultError> {
    use std::io::Write as _;

    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)
        .map_err(|err| VaultError::Backend(format!("open {}: {err}", path.display())))?;
    let res = (|| {
        file.write_all(bytes)
            .map_err(|err| VaultError::Backend(format!("write {}: {err}", path.display())))?;
        file.sync_all()
            .map_err(|err| VaultError::Backend(format!("sync {}: {err}", path.display())))
    })();
    if res.is_err() {
        drop(file);
        drop(fs::remove_file(path));
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_vault_roundtrip_and_redacted_debug() {
        let mut vault = MemoryVault::new();
        vault
            .put("srv-1:u-1", "super-secret-token-123456")
            .expect("put");
        assert_eq!(
            vault.get("srv-1:u-1").expect("get").as_deref(),
            Some("super-secret-token-123456")
        );
        let debug_str = format!("{:?}", SecretValue::new("super-secret-token-123456"));
        assert_eq!(debug_str, "[REDACTED]");
        assert_eq!(
            SecretValue::new("super-secret-token-123456").masked_preview(),
            "••••3456"
        );
        vault.delete("srv-1:u-1").expect("delete");
        assert_eq!(vault.get("srv-1:u-1").expect("get after delete"), None);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn encrypted_vault_seals_on_disk_detects_tampering_and_migrates_legacy() {
        let dir = std::env::temp_dir().join(format!("finsh-enc-vault-test-{}", std::process::id()));
        if dir.exists() {
            fs::remove_dir_all(&dir).expect("clean prior test dir");
        }
        fs::create_dir_all(&dir).expect("mkdir");
        let path = dir.join("vault.enc");
        let legacy = dir.join("vault.json");
        fs::write(&legacy, r#"{"srv-legacy":"old-tok-42"}"#).expect("write legacy");

        let mut key = [0_u8; KEY_LEN];
        OsRng.fill_bytes(&mut key);

        {
            let mut vault = EncryptedVault::open_with_key(&path, key).expect("open new vault");
            let migrated = vault.migrate_legacy_json(&legacy).expect("migrate");
            assert_eq!(migrated, 1);
            assert!(!legacy.exists());
            vault.put("srv-1:u-1", "tok-999").expect("put token");
        }

        // Verify ciphertext on disk is sealed with FNSH1 magic and does not contain plaintext.
        let disk_bytes = fs::read(&path).expect("read vault.enc");
        assert!(disk_bytes.starts_with(VAULT_MAGIC));
        assert!(!disk_bytes.windows(7).any(|w| w == b"tok-999"));

        // Reopen with same key succeeds.
        {
            let vault = EncryptedVault::open_with_key(&path, key).expect("reopen");
            assert_eq!(
                vault.get("srv-legacy").expect("legacy").as_deref(),
                Some("old-tok-42")
            );
            assert_eq!(
                vault.get("srv-1:u-1").expect("token").as_deref(),
                Some("tok-999")
            );

            // Named AAD sealing rejects wrong name.
            let sealed = vault
                .seal_named("seerr.cookie", b"connect.sid=abc")
                .expect("seal");
            assert_eq!(
                vault.open_named("seerr.cookie", &sealed).expect("open"),
                b"connect.sid=abc"
            );
            assert!(vault.open_named("wrong.name", &sealed).is_err());
        }

        // Wrong key fails authentication.
        let mut wrong_key = key;
        wrong_key[0] ^= 0xff;
        assert!(EncryptedVault::open_with_key(&path, wrong_key).is_err());

        fs::remove_dir_all(&dir).expect("clean test dir");
    }
}
