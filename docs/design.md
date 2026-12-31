# Finsh Design System

Finsh ships with a dark theme. Neutral dark surfaces keep chrome quiet so artwork, progress bars, and playback controls carry the color.

## Where things live

- `src/theme.json`: color and radius tokens, loaded through `nsh.json` `"theme"`. Apply them as classes (`bg-card`, `text-muted-foreground`).
- `src/theme.ts`: layout metrics computed in code (breakpoints, insets, card widths, aspect ratios).
- `src/std/`: plain `Result`, `Option`, and `Remote` helpers for error handling and state.
- `src/ui/`: styled controls built over `nsh/base`. Screens use these instead of importing raw `nsh/base` controls directly.
- `src/screens/`, `src/shell/`: screens and the surrounding navigation chrome.
- `src/data/`: data adapters and pagination. `source.ts` defines the interface, `bridge.ts` talks to the native engine, `demo.ts` serves the fixture library in `src/fixtures.ts`, and `pager.ts` handles virtualized page appends.
- `src/player/`: playback session state, subtitles, trickplay, music queue, and player menus.
- `src/types.ts`: UI domain types. Only `bridge.ts` decodes raw bridge JSON.

## Color

| Token | Value | Use |
|---|---|---|
| `background` | `#141417` | Page surface |
| `card`, `sidebar` | `#0d0d0f` | Sidebar, inputs, grouped rows |
| `muted`, `secondary`, `popover` | `#1d1d21` | Secondary buttons, popups, selected nav items |
| `accent` | `#2b2b2e` | Hover wash |
| `border`, `sidebar-border` | `#1d1d21` | Subtle dividers against `card` and `sidebar` |
| `border-strong`, `input` | `#2b2b31` | Dividers against `background`, control outlines |
| `foreground` | `#c8c7c7` | Body text |
| `foreground-strong` | `#ffffff` | Headings and primary titles |
| `muted-foreground` | `#84848c` | Captions, metadata, secondary labels |
| `primary` | `#5197ed` | Main screen action, playback progress, active selection |
| `primary-hover`, `ring` | `#66a5f0` | Primary hover state and solid keyboard focus ring |
| `primary-active` | `#3d84dc` | Pressed primary button |
| `destructive`, `success`, `warning` | `#cb7676`, `#4d9375`, `#e6cc77` | Error, watched/positive, and warning states |

Focus rings are solid rather than translucent so they stay legible over bright poster artwork.

Keep literal hex values inside `src/theme.json` or an item's fallback `art` gradient. Plain white and black are fine directly over artwork where page tokens do not apply.

## App icon

The icon is a fin-shaped play mark over a wake, stored in `assets/icon/`. Each platform takes its own asset in `nsh.json`: `square` for iOS and web, `rounded` for Linux and Windows, `macos` with platform padding, and a foreground plus monochrome layer for Android. Android reads those two layers as PNG, so re-export them whenever their SVGs change:

```sh
rsvg-convert -w 1024 assets/icon/android-foreground.svg -o assets/icon/android-foreground.png
rsvg-convert -w 1024 assets/icon/android-monochrome.svg -o assets/icon/android-monochrome.png
```

Alternate icon explorations live in `assets/icon-concepts/`.

## Type, spacing, shape

- System font throughout: 12pt for captions, 14pt for controls and lists, 16pt for body copy and section headers, 24pt and above for page and detail titles.
- Display sizes (30pt and up) require `leading-tight` to prevent clipped descenders.
- Spacing steps in multiples of 4pt. Page insets vary by layout.
- Corner radii: 4px for pills and segments, 6px for controls, 8px for cards and panels, 12px for dialogs.
- Borders are 1pt. Only floating popups cast a shadow.

## Cards

| Shape | Ratio | Used for |
|---|---|---|
| Poster | 2:3 | Movies and shows |
| Wide | 16:9 | Continue Watching, Next Up, and episodes |
| Square | 1:1 | Albums |
| Person | Circle | Cast and crew, falling back to initials without a portrait |

`Artwork` displays the server image when a URL is present, and otherwise renders a gradient from the item's deterministic `art` colors. Playback progress sits in a 4pt bar inset from the bottom edge. Watched items show a check badge so watched state never relies on color alone.

Large library grids render through `MediaGrid` (virtualized NSH `<List>` with `ReadonlyListSource` page appends and lookahead image prefetching).

## Layout

`src/layout.ts` selects one of four layouts automatically. Users can override the choice in Settings or the command palette, and that choice persists across launches.

| Layout | Automatic when | Navigation | Page inset |
|---|---|---|---|
| Phone | Narrower than 768pt | Bottom tabs: Home, Libraries, Search, Settings | 16pt |
| Tablet | 768pt to 1099pt, or wider on touch devices | Icon rail listing every library | 24pt |
| Desktop | 1100pt and wider | Sidebar with search, every library, and account switcher | 32pt |
| TV | System reports TV idiom | Single top navigation row | 48pt, scaled |

Below 600pt every layout collapses to Phone. Per-layout dimensions live in the `metrics` table in `src/theme.ts`.

### TV

- UI dimensions scale with window width (`scale()`) because point width alone does not reflect viewing distance. Typography scales through `tvTheme()`, and layout metrics scale through `src/theme.ts`.
- Arrow keys move focus to the nearest reachable control (`src/focus.ts`), keeping left and right movement inside the current row. Interactive controls register via `Press` (or `useFocusStop` on cards), and each page marks its main action `primary`.
- Focused cards lift slightly and show the focus ring. Cards omit secondary overlay buttons on TV.
- Inside the player, left and right arrows seek until Down steps into the transport controls; Up steps back out.

### Cross-platform details

- Desktop windows hide the native title bar. `WindowBar` handles dragging and hosts the Back button.
- Desktop pages scroll behind the title bar so hero artwork reaches the top edge. `PageHeader` offsets content below the bar, and a subtle top gradient keeps window buttons readable.
- Icon-only buttons set `hint` on `Press` (plus `keys` when bound to a shortcut). Tooltips appear after 500ms of hover.
- Use `Dropdown` or `Select` for menus. On Linux, menus and tooltips render inside the window to avoid host GTK themes framing or collapsing native popovers.
- Phones place Back over the detail hero below the safe-area inset.
- Touch targets are at least 44pt tall. Pointer-fine desktop layouts tighten controls to 36pt.

## Home

Home is a scannable overview without a hero banner. Rows appear in order: My Media (library tiles), Continue Watching, Next Up, then Recently Added per library. Empty rows stay hidden. Clicking a row heading opens that library.

Selecting a wide card opens its details page. Its round play button starts or resumes playback immediately.

## Accounts

- `Accounts` lists every saved sign-in across servers. It opens from the sidebar, Settings, the command palette, or at launch when no session is active.
- Accounts sort by most recently used. The sidebar shows the last two for one-click switching, the tablet rail shows one, and the command palette shows three. `mod+shift+p` swaps back to the previous account.
- Expired credentials reopen the sign-in form prefilled with the server URL and username.
- Switching accounts requires no password and resets the navigation stack to Home with a fresh shell tree.
- Signing out removes only the active account; other saved accounts remain intact.
- The sign-in screen lists public server users when the server exposes them, and signs in immediately for passwordless profiles.

## Marks, collections, and people

- Watched and favorite toggles sit beside Play on detail pages, and each episode row includes its own watched toggle. Toggles update optimistically and revert with a notice if the server rejects the request.
- Favorites aggregates hearted items across all libraries. Collections lists box sets and playlists.
- Selecting a cast or crew member opens all titles crediting them on the server. Movie and show detail pages finish with More Like This.

## Seerr, ratings, and admin

- Settings > Services configures Seerr (Jellyfin, Plex, local credentials, or API key) and external rating providers. Credentials are scoped to the active account.
- Connecting Seerr adds Discover to navigation (requests, trending, popular movies/shows, and search) with status badges showing library availability, pending requests, or approvals.
- Requesting a series prompts for seasons with all seasons preselected. Search and the command palette link out to Seerr when local results miss a title.
- External ratings load asynchronously after the detail page renders and omit their section when no keys are configured.
- Administrator accounts unlock an Admin section for server overview, active sessions, scheduled tasks, libraries, plugins, users, and logs.

## Filters

- Libraries filter by All, Unwatched, or Watched (music libraries omit watched filters) and sort by Recently added, Title, Newest first, or Top rated.
- Clicking a genre pill on any detail page opens that genre across all libraries.

## Loading and errors

- Loads stay quiet for 250ms before showing shaped skeletons or a spinner (`LoadingState`). Refreshes keep existing content visible while revalidating.
- Failed loads report a plain-language message and offer Try Again in place (`ErrorState`).
- Playback progress reports run in the background; a failed report never interrupts video playback.

## Player

The player opens over the shell so closing it returns to the exact scroll position and route left behind. Controls draw in white over dark edge gradients, auto-hide after 3 seconds of idle time, and remain visible while paused, buffering, or inspecting a menu.

Text subtitles load as WebVTT and render over the video. Image subtitles (PGS, VobSub) and audio track changes request a fresh stream from the server.

When an item has two or more chapters, the seek bar marks chapter boundaries, displays the current chapter title, and opens a chapter jump menu. Hovering or dragging the seek bar shows the timestamp, chapter name, and trickplay preview frame when available.

During intro, recap, preview, commercial, or credit segments, a Skip button appears regardless of control visibility. Pressing `s` triggers it (or Return on a remote when controls are unfocused).

Music playback runs in a persistent `MiniPlayer` bar at the bottom of the shell.

| Key | Action |
|---|---|
| `space`, `k` | Play or pause |
| `left`, `j` / `right`, `l` | Seek back or forward 10 seconds |
| `m` | Mute |
| `i` | Toggle stream info (delivery method, codecs, tracks, stalls, URL) |
| `s` | Skip active intro, recap, or credits segment |
| `f` | Toggle full screen |
| `escape` | Close open menu, exit full screen, or close player |

## Keyboard

`mod+p` or `mod+k` opens the command palette with resume shortcuts, navigation targets, account switches, layout toggles, and live server search. Return opens the highlighted entry; `mod+o` plays it directly when playable.

| Key | Action |
|---|---|
| `mod+1` to `mod+9` | Home, libraries in order, then Settings |
| `mod+f` | Search |
| `mod+r` | Refresh active data |
| `mod+,` | Settings |
| `mod+shift+p` | Switch to previous account |
| `escape` | Back |

## Motion

| Change | Motion | Reduced motion |
|---|---|---|
| Button or card pressed | Scales to 0.97 in 150ms | No scaling |
| Nav item hovered | Background fades in 100ms | Same |
| Segment or tab selected | Sliding indicator (`nsh/base`) | Follows system setting |
| Detail or player route pushed | Platform page transition | Follows system setting |
| Horizontal rail paged | Animated scroll | Follows system setting |
| Top-level section changed | Instant swap | Instant swap |
