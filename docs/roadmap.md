# Finsh Roadmap

## M0: Bootstrap & App Shell
- Private repo, Apache-2.0 license, Rust workspace, `xtask check` + `xtask deps`.
- Mixed NSH app (`App.tsx` + `ext/finsh-native`) compiling and passing headless `nsh test`.
- Responsive navigation shell (desktop sidebar, mobile bottom bar, web layout) and design tokens.

## M1: Connect & Browse
- Multi-server connection screen (server URL validation, password auth, Quick Connect).
- Home hub: Continue Watching, Next Up, Recently Added.
- Library views (Movies, Shows, Music), item detail pages (seasons, episodes, cast, media info), instant search.

## M2: Playback v1 (NSH `<Video>`)
- Device profile generation per platform and `PlaybackInfo` stream negotiation.
- HLS/MP4 playback via NSH's built-in `<Video>` view.
- Custom player HUD: seek bar, trickplay previews, audio/subtitle track picker, Up Next overlay, Jellyfin progress reporting.

## M3: Direct Play & OS Integration
- `libmpv` `nshm` video surface for desktop and mobile (MKV, HEVC/AV1, HDR, client-side ASS/SSA/PGS subtitles).
- Web playback stack (`hls.js` + `libass-wasm`/JASSUB).
- OS media controls (MPRIS, SMTC, Now Playing, MediaSession), Picture-in-Picture, sleep prevention.

## M4: Offline & Extras
- Offline downloads and watch-progress sync outbox.
- Background music playback and queue management.
- SyncPlay and Live TV.
