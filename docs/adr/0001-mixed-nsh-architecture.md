# ADR 0001: Mixed NSH Architecture (TSX UI + Rust `nshm` Backend)

## Status
Accepted

## Context
Finsh targets desktop (Linux, macOS, Windows), mobile (iOS, Android), and Web from a single codebase using Longbridge Native Shell (`nsh`). NSH supports both Pure Rust (`--template rust`) and Mixed (`--template mixed`, TSX UI + Rust `nshm` crates).

## Decision
Use the Mixed template:
- Author all domain logic, Jellyfin networking, caching, secret storage, device profiles, and native playback surfaces in strictly layered Rust crates (`crates/*` + `ext/finsh-native`).
- Author the responsive GUI, design tokens, and player HUD in TSX (`App.tsx`, `src/`).

## Consequences
- **Positive:** Instant TSX hot reload during UI iteration; Tailwind utility styling; auto-generated `.nsh/types/finsh-native.d.ts` enforcing a typed contract between Rust and UI; access to NSH's TSX-only `--headless`/`--background` test modes and `--split` web bundling; clean file-ownership boundary between backend and GUI work.
- **Negative:** QuickJS sits between TSX and Rust, so large datasets must stay paginated in Rust rather than serialized wholesale to JS.
