# Finsh Roadmap

## M0: Bootstrap & App Shell (Done)
- Private repo, Apache-2.0 license, Rust workspace, `xtask check` + `xtask deps`.
- Mixed NSH app (`App.tsx` + `ext/finsh-native`) compiling and passing headless `nsh test`.
- Klang Dark theme, responsive navigation shell (desktop sidebar, mobile bottom bar), and starter screens.

## M1: Connect & Browse (Done)
- Server connection screen (server URL validation, password auth, Quick Connect).
- Home hub, library grids (Movies, Shows, Music), item detail pages (seasons, episodes, cast, scores, tracks), instant search.
- Persistent `FileVault` + WAL `SqliteStore` + real HTTP `finsh-mock` server (`malm run mock`).

## M2: Playback v1 & Mock Streaming (Done)
- Device profile generation per platform and `PlaybackInfo` stream negotiation.
- HLS/MP4 playback via NSH's `<Video>` view with custom player HUD (seek bar, chapters, audio/subtitle track picker, Subtitles Off, progress reporting).
- Session restore on launch and 120-second Range-capable MP4 + HLS mock streams.

## M2.5: Multi-Profile, Multi-Server & Home Polish (In Progress)
- **Home overview:** Per-library `Recently Added in {Library}` rows (`GET /Users/{id}/Items/Latest?ParentId=...`), My Media shortcuts, Continue Watching, and Next Up above the fold.
- **Multi-profile & multi-server:** Multiple saved `AccountProfile`s keyed by `(server_id, user_id)` in `finsh-vault` and `finsh-store`, instant profile/server switching without signing out, optional local LAN URL fallback, and `GET /Users/Public` avatar sign-in picker.
- **Linux GStreamer capability probing:** Auto-detect installed GStreamer demuxers/decoders (`qtdemux`, `matroskademux`, `avdec_h265`, `flacdec`) so `DeviceProfile` never advertises formats the host cannot demux, plus a `flake.nix` devShell shipping full GStreamer plugins.
- **Daily-driver Jellyfin actions:** Mark Played / Unplayed, Favorites, Collections, Playlists, Similar items ("More Like This"), Person/Actor pages, `ProviderIds` (`Imdb`, `Tmdb`, `Tvdb`, `AniList`), `MediaSegments` (Skip Intro / Skip Credits), Up Next auto-play, and Trickplay seek previews.

## M3: Seerr, Ratings, Direct Play & OS Integration
- **Seerr (`crates/finsh-seerr`):** Jellyseerr / Overseerr / Seerr `/api/v1/*` integration with Jellyfin SSO or API key, Discover/Trending rails, unified search with Available/Requested/Processing badges, 1-click movie requests, and TV season-picker requests.
- **External Ratings (`crates/finsh-ratings`):** TVDB v4 API + optional MDBList/OMDb aggregator (IMDb, Rotten Tomatoes, Metacritic, Letterboxd, AniList) keyed by Jellyfin `ProviderIds` and cached in SQLite.
- **Direct Play (`libmpv` `nshm` surface):** MKV, HEVC/AV1, HDR/Dolby Vision, lossless audio, client-side ASS/SSA + PGS/VobSub subtitles.
- **OS media integration:** MPRIS (Linux), SMTC (Windows), Now Playing (iOS/macOS), MediaSession (Android), Picture-in-Picture, wake lock.
- **Web target (`malm run mock web`):** `wasm32` HTTP/storage backend and `hls.js` + `libass-wasm`/JASSUB web playback.

## M4: Offline & Extras
- Offline downloads (video + music) with watch-progress sync outbox.
- Persistent music mini-player, playback queue, and background audio.
- SyncPlay and Live TV / DVR.
