# Finsh Architecture

Finsh splits headless media/Jellyfin logic in Rust from responsive native UI in TSX via Longbridge Native Shell (`nsh`).

## Crate Layering

Enforced by `cargo run -p xtask -- deps`:

```text
Base (zero internal deps, 100% sync):
  finsh-core   -> domain types, device profiles, validation
  finsh-vault  -> SecretVault trait & token storage

Backend (depends only on finsh-core):
  finsh-api     -> Jellyfin REST/WS protocol, Quick Connect, URL builders
  finsh-store   -> CacheStore trait (SQLite WAL/FTS5 on native, browser storage on web)
  finsh-player  -> MediaPlayer trait, stream resolution, platform player backends
  finsh-seerr   -> Jellyseerr / Overseerr discovery and request client
  finsh-ratings -> External ratings client (TVDb / MDBList)
  finsh-mock    -> Local HTTP mock Jellyfin/Seerr server for dev and end-to-end tests

Engine (headless, depends on Base + Backend, excluding finsh-mock):
  finsh-engine  -> authoritative session, library pagination/cache, playback coordinator

NSH Bridge (depends on finsh-core + finsh-engine + finsh-player + nsh-*):
  finsh-native  -> #[native_module("finsh-native")] exporting classes, modules, and native views to TSX

Apps / Tooling:
  finsh-mock-cli (apps/finsh-mock) -> standalone CLI wrapper around finsh-mock
  xtask                            -> workspace verification gate and dependency checks

UI Layer (TSX):
  App.tsx, src/ -> responsive desktop/mobile/web views, design tokens, headless *.test.tsx tests
```

## Portability (`native` + `wasm32`)

Because `nsh` targets Linux, macOS, Windows, iOS, Android, and Web, `finsh-core` and `finsh-engine` must stay platform-agnostic. Platform-specific HTTP clients, keyrings, SQLite databases, and media players live behind traits in `finsh-api`, `finsh-vault`, `finsh-store`, and `finsh-player`.

## Bridge Performance Rule

Never serialize entire Jellyfin libraries across the QuickJS boundary. Keep indexing, search, and caching in Rust (`finsh-store` + `finsh-engine`) and hand TSX paginated viewport slices.
