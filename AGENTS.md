# Finsh Agent Guide

Read this file first before making any changes.

## Project Summary

Finsh is a cross-platform native Jellyfin client built in Rust and TSX on Longbridge Native Shell (`nsh`), targeting desktop (Linux GTK 4, macOS AppKit, Windows Win32, GPUI), mobile (iOS UIKit, Android Views), and Web from one codebase:

- **`finsh-core`** (`crates/finsh-core`): Pure synchronous domain models (servers, users, libraries, media items, tracks, playback state, device profiles) and validation. Zero Tokio, zero inter-crate dependencies.
- **`finsh-vault`** (`crates/finsh-vault`): Encrypted secret/token storage abstraction (`SecretVault` + OS keyring / encrypted file / in-memory backends). Zero inter-crate dependencies.
- **`finsh-api`** (`crates/finsh-api`): Typed Jellyfin REST & WebSocket protocol client, Quick Connect, `PlaybackInfo`, and deterministic image/stream URL builders.
- **`finsh-store`** (`crates/finsh-store`): Local cache persistence (`CacheStore` trait: SQLite WAL/FTS5 on native, browser storage on web, in-memory for tests).
- **`finsh-player`** (`crates/finsh-player`): `MediaPlayer` trait, device profile negotiation, and playback backends (M2 `<Video>` HLS/MP4; M3 `libmpv` native surface + web `hls.js`/JASSUB).
- **`finsh-seerr`** (`crates/finsh-seerr`): Jellyseerr / Overseerr discovery and media request client.
- **`finsh-ratings`** (`crates/finsh-ratings`): External media ratings client (TVDb / MDBList).
- **`finsh-mock`** (`crates/finsh-mock`, CLI in `apps/finsh-mock`): Local HTTP mock Jellyfin/Seerr server with procedural PNG artwork for development and end-to-end tests.
- **`finsh-engine`** (`crates/finsh-engine`): Headless authoritative session, library, and playback coordinator, 100% unit-testable with mock backends.
- **`finsh-native`** (`ext/finsh-native`): NSH `nshm` crate exporting typed `#[module]`, `#[class]`, and `#[component]` bindings to TSX (auto-generates `.nsh/types/finsh-native.d.ts`).
- **TSX UI** (`App.tsx`, `src/`): Responsive native UI across desktop, mobile, and web with `nsh/base`, design tokens, and headless `*.test.tsx` tests.

## Required Reading

- [Architecture Spec](docs/specs/architecture.md): Crate layering, WASM/native split, and `nshm` bridge contract
- [Roadmap](docs/roadmap.md): Milestones M0 through M4
- [ADR 0001](docs/adr/0001-mixed-nsh-architecture.md): Why Mixed (TSX + Rust `nshm`) over Pure Rust
- [Rust Conventions](.agents/rust-conventions.md): Workspace Rust 2024 rules and `unsafe` policy
- [Git Workflow](.agents/git-workflow.md): Branching, commits, and PR gate

## Non-Negotiable Rules

1. **Respect crate layering** (enforced by `cargo run -p xtask -- deps`):
   - `finsh-core` and `finsh-vault` are base crates and never depend on any other `finsh-*` crate.
   - `finsh-api`, `finsh-store`, `finsh-player`, `finsh-seerr`, `finsh-ratings`, and `finsh-mock` depend only on `finsh-core`.
   - `finsh-engine` depends only on `finsh-core`, `finsh-vault`, `finsh-api`, `finsh-store`, `finsh-player`, `finsh-seerr`, and `finsh-ratings`, and stays 100% headless.
   - `finsh-native` depends only on `finsh-core`, `finsh-engine`, and `finsh-player` (plus `nsh-*`).
   - `finsh-mock-cli` (`apps/finsh-mock`) depends only on `finsh-mock`.
   - Library crates (`crates/*`) use `thiserror`, never `anyhow`.
2. **Keep core and engine portable to `wasm32`:** Never leak OS-only types (SQLite handles, OS keyrings, `libmpv` pointers) into `finsh-core` or `finsh-engine`. Keep them behind traits in backend crates.
3. **Strict lints:** `unsafe_code = "forbid"`, `clippy::pedantic`, `unwrap_used`, `expect_used`, `panic`, `todo`, `unimplemented`, `dbg_macro`, `print_stdout`, and `print_stderr` are denied outside `#[cfg(test)]`. Never use bare `#[allow(...)]`; use `#[expect(lint, reason = "...")]` on the smallest item.
4. **Never push directly to `main`** after initial bootstrap. Work on feature/fix branches and open a PR.
5. **Run `cargo run -p xtask -- check` before every commit:** Formatting, crate layering, `clippy -D warnings`, `cargo test`, `nsh check`, and `nsh test` must all pass cleanly.
