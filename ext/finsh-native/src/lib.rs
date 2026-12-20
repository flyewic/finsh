//! NSH native module (`nshm`) bridging Finsh's Rust core/engine to TSX views.
//!
//! TypeScript declarations are generated into `.nsh/types/finsh-native.d.ts`
//! from the `#[native_module]`, `#[module]`, `#[class]`, and `#[component]`
//! items registered here.

use finsh_core::{DeviceProfile, ServerProfile};
use nsh_core::prelude::*;

/// Exports the `finsh-native` NSH module to TSX.
#[native_module("finsh-native")]
fn native(registry: &mut Registry) {
    registry.module::<FinshMeta>().class::<FinshSession>();
}

/// Pure metadata and validation helpers exposed to TSX.
#[derive(Debug)]
#[module]
pub struct FinshMeta;

#[module]
impl FinshMeta {
    /// Returns the crate version of `finsh-native`.
    pub fn version() -> String {
        env!("CARGO_PKG_VERSION").to_owned()
    }

    /// Normalizes a Jellyfin server URL or returns an empty string if invalid.
    pub fn normalize_server_url(raw: String) -> String {
        ServerProfile::new("preview", "Preview", raw)
            .map(|profile| profile.base_url)
            .unwrap_or_default()
    }

    /// Returns the baseline device profile as JSON for inspection and debugging.
    pub fn baseline_device_profile_json(name: String) -> String {
        let profile = DeviceProfile::baseline(name);
        serde_json::to_string(&profile).unwrap_or_default()
    }
}

/// Stateful bridge handle owned by the TSX UI.
#[derive(Debug, Default)]
#[class]
pub struct FinshSession {
    server_url: Option<String>,
    username: Option<String>,
}

#[class]
impl FinshSession {
    /// Creates an unauthenticated [`FinshSession`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Records the active server URL if valid; returns whether it was accepted.
    pub fn set_server_url(&mut self, raw: String) -> bool {
        match ServerProfile::new("active", "Server", raw) {
            Ok(profile) => {
                self.server_url = Some(profile.base_url);
                true
            }
            Err(_) => false,
        }
    }

    /// Returns the currently configured server URL, or an empty string if unset.
    #[getter]
    pub fn server_url(&self) -> String {
        self.server_url.clone().unwrap_or_default()
    }

    /// Returns the signed-in username, or an empty string when signed out.
    #[getter]
    pub fn username(&self) -> String {
        self.username.clone().unwrap_or_default()
    }

    /// Returns whether a user session is active.
    #[getter]
    pub fn is_signed_in(&self) -> bool {
        self.username.is_some()
    }
}
