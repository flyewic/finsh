# Rust Conventions

- **Edition & Toolchain:** Rust 2024 (`1.99.1`), resolver 3.
- **Error Handling:** Library crates (`crates/*`, `ext/*`) use `thiserror`. Only `xtask` uses `anyhow`.
- **No Panics in Production:** `unwrap_used`, `expect_used`, `panic`, `todo`, `unimplemented`, `dbg_macro`, `print_stdout`, and `print_stderr` are denied outside `#[cfg(test)]`.
- **Unsafe Policy:** Workspace forbids `unsafe_code`. Future FFI (such as `libmpv` bindings) must live in a tiny, isolated, documented module or crate with an explicit justification.
- **Targeted Suppressions:** Never use `#[allow(...)]`. Always use `#[expect(lint, reason = "...")]` on the smallest enclosing item.
- **Deterministic Tests:** Unit tests must run headless with zero network calls or wall-clock sleeps. Use mock traits (`JellyfinClient`, `CacheStore`, `SecretVault`, `MediaPlayer`).
