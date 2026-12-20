# Finsh Design System

Dark only for now. The palette is Klang Dark, which is also the maintainer's KDE color scheme. Chrome stays quiet so artwork and progress carry the color.

## Where things live

- `src/theme.json`: color and radius tokens, loaded through `nsh.json` `"theme"`. Use them as classes (`bg-card`, `text-muted-foreground`).
- `src/theme.ts`: numbers that layout code computes with (breakpoint, insets, card widths, aspect ratios).
- `src/ui/`: styled controls over `nsh/base`. Screens use these and don't import `nsh/base` controls for anything a `src/ui` control covers.
- `src/screens/`, `src/shell/`: screens, and the navigation around them.
- `src/data/`: where screens get their data. `source.ts` is the interface, `bridge.ts` the signed-in server, `demo.ts` the sample library in `src/fixtures.ts`. Screens call `source()` and can't tell which they have.
- `src/player/`: playback state, subtitles and the player's menus.
- `src/types.ts`: the shapes screens draw. Only `bridge.ts` knows the bridge's JSON.

## Color

| Token | Value | Use |
|---|---|---|
| `background` | `#1a1a1e` | Page |
| `card`, `sidebar` | `#121214` | Sidebar, inputs, grouped rows |
| `muted`, `secondary`, `popover` | `#242428` | Secondary buttons, popups, selected nav item |
| `accent` | `#2a2a2f` | Hover wash |
| `border` | `#222225` | Hairline against `card` |
| `border-strong`, `input` | `#323238` | Hairline against `background`, control outlines |
| `foreground` | `#c8c7c7` | Body text |
| `foreground-strong` | `#f2f2f3` | Titles |
| `muted-foreground` | `#84848c` | Secondary text |
| `primary` | `#5197ed` | One main action per screen, progress, selection |
| `ring` | `#66a5f0` | Keyboard focus |
| `destructive`, `success`, `warning` | `#cb7676`, `#4d9375`, `#e6cc77` | Status |

Klang draws its focus ring at 35% opacity. Finsh uses a solid one, because it has to show up on top of artwork.

Literal colors belong in `theme.json` or an item's `art`. White and black are fine over artwork, where the page tokens don't apply.

## App icon

A play button shaped like a fin, over its wake, in `assets/icon/`. `nsh.json` picks a file per platform, because each shapes icons its own way: `square` for iOS and the web, `rounded` for Linux and Windows, `macos` with its margin, and a foreground with a monochrome version for Android. NSH reads Android's two only as PNG, so export them again after a change to their SVGs:

```sh
rsvg-convert -w 1024 assets/icon/android-foreground.svg -o assets/icon/android-foreground.png
rsvg-convert -w 1024 assets/icon/android-monochrome.svg -o assets/icon/android-monochrome.png
```

The other ideas are in `assets/icon-concepts/`.

## Type, spacing, shape

- System font. 12 for captions, 14 for controls and lists, 16 for body text and section titles, 24 and up for page and details titles.
- Display sizes (30 and up) need `leading-tight`. Without it descenders are clipped.
- Spacing is in steps of 4. Page insets are under Layout.
- Radius: 4 for pills and segments, 6 for controls, 8 for cards and panels.
- Borders are 1pt. Only popups get a shadow.

## Cards

| Shape | Ratio | Used for |
|---|---|---|
| Poster | 2:3 | Movies, shows |
| Wide | 16:9 | Continue Watching, Next Up, episodes |
| Square | 1:1 | Albums |
| Person | Circle | Cast and crew, with initials when there's no portrait |

`Artwork` shows the server image when the item has a URL, and a gradient from the item's `art` colors when it doesn't. Progress is a 4pt bar inset from the bottom edge. Watched items get a check, so state never depends on color alone.

## Layout

`src/layout.ts` picks one of four layouts. Settings and the palette can pin one, which is kept across launches.

| Layout | Automatic when | Navigation | Page inset |
|---|---|---|---|
| Phone | Narrower than 768 | Bottom tabs: Home, Libraries, Search, Settings | 16 |
| Tablet | 768 to 1099, and wider on touch devices | Icon rail with every library | 24 |
| Desktop | 1100 and wider | Sidebar with search, every library and the account | 32 |
| TV | The system says it's a TV | One row on top | 48, scaled |

Below 600 every layout gives way to the phone's. Numbers that differ between layouts live in the `metrics` table in `src/theme.ts`.

### TV

- Everything grows with the window (`scale()`), because a TV's width in points says nothing about how far away it is. Text does it through the theme, the rest through `theme.ts`.
- Arrows move the focus to the nearest control that way (`src/focus.ts`). Sideways stays in the row. Use `Press` for buttons, so the arrows can reach them, and mark a page's main button `primary`.
- The focused card grows and gets the ring. Cards have no second button.
- In the player, arrows seek until Down steps into the controls. Up steps back out.

### Everywhere

- Desktop windows hide the system title bar. `WindowBar` takes its place, moves the window, and holds the Back button.
- On desktops, pages scroll behind the title bar and pictures reach the window's top edge. `PageHeader` starts below it, and a light shade keeps the window's buttons readable.
- A button without text needs a `hint` on its `Press`, plus `keys` when a shortcut does the same. It shows after the mouse has rested there for half a second.
- Use `Dropdown` (or `Select`) for lists. On Linux it and the hints draw inside the window, because GTK themes can frame and squash NSH's own popups.
- Phones put Back over the hero, below the status bar.
- Touch targets are 44pt or taller. With a mouse, controls shrink to about 36pt.

## Home

An overview, with no featured item. From the top: My Media (a tile for each library), Continue Watching, Next Up, then Recently Added for each library. Empty rows are left out. The first three fit a 1280 × 820 window. A row's title opens its library.

A wide card opens the item's details. The round button on it resumes or plays right away.

## Accounts

- "Who's watching?" (`Accounts`) lists every saved sign-in, on any server. It opens from the sidebar, Settings and the palette, and at launch when nobody is signed in.
- The order accounts were last used in is stored. The last two are one press away in the sidebar, the last one in the tablet rail, and the palette lists three. `Ctrl+Shift+P` flips to the account before this one. On phones and TVs the portrait opens the list.
- A saved sign-in that expired opens the form, filled in.
- Switching needs no password and starts over on Home. The shell is built anew, so nothing of the last account stays.
- Signing out forgets that account. The others stay.
- The sign-in form shows the people the server lists. Someone without a password is signed in right away.

## Marks and people

- Watched and favorite buttons sit next to Play, and every episode has its own watched button. A mark shows at once and goes back, with a message, when the server refuses it.
- Favorites lists everything with a heart, from every library. Wide layouts have it in the navigation, phones at the top of Libraries.
- Cast cards open everything the person worked on. Movies and shows end in More Like This.

## Seerr and ratings

- Settings > Services connects Seerr (with Jellyfin, Plex, an email or an API key) and the rating sites. Both belong to the open account, and switching accounts switches them.
- With Seerr, Discover joins the navigation: requests, trending and popular titles, and a search. A badge says what's in the library, requested or waiting for approval.
- A show asks which seasons, with all of them chosen. Search and the palette offer Seerr for what the library doesn't have.
- Details pages show the scores that came back, after the page itself. Without keys there's nothing in their place.

## Filters

- Libraries narrow to All, Unwatched or Watched. Music has no watched filter.
- A genre on a details page opens everything in that genre, across libraries.

## Loading and errors

- A load shows nothing for 250ms, then grey blocks in the shape of the content or a spinner (`LoadingState`). Refreshes keep the old content on screen.
- A failed load says what happened and offers Try Again in place (`ErrorState`).
- Playback reports progress in the background. A report that fails never interrupts the video.

## Player

The player is a page over the whole app. Its controls are white on black gradients, hide after 3 seconds without input, and stay while the video is paused, loading or has a menu open.

Text subtitles are fetched as WebVTT and drawn over the video. Picture subtitles (PGS, VobSub) and other audio tracks need a new stream from the server.

With two or more chapters, the seek bar marks where each starts, the current one's name sits above it, and a menu jumps between them.

Pointing at the seek bar, or dragging its thumb, shows that moment above it: a small picture when the server has trickplay images, the chapter and the time.

During an intro, recap, preview, ad or the credits a Skip button stays on screen, with or without the controls. `S` presses it, and so does Return on a remote while the controls are out of focus.

On Linux, video needs the `gst-plugins-good` and `gst-libav` GStreamer packages.

| Key | Action |
|---|---|
| `space`, `k` | Play or pause |
| `left`, `j` / `right`, `l` | Back or forward 10 seconds |
| `m` | Mute |
| `i` | Stream info: how the video is sent, its size, tracks, stalls and address |
| `s` | Skip the intro, recap or credits |
| `f` | Full screen |
| `escape` | Closes the menu, then full screen, then the player |

## Keyboard

`mod+p` or `mod+k` opens the palette: things to resume, places, actions, layouts, and a live search of the server. Return opens the highlighted row and `mod+o` plays it.

| Key | Action |
|---|---|
| `mod+1` to `mod+9` | Home, then the libraries, then Settings |
| `mod+f` | Search page, with every result |
| `mod+r` | Refresh |
| `mod+,` | Settings |
| `escape` | Back |

## Motion

| Change | Motion | Reduced motion |
|---|---|---|
| Button or card pressed | Scales to 0.97 in 150ms | No scaling |
| Nav item hovered | Background fades in 100ms | Same |
| Segment or tab selected | Indicator slides (`nsh/base`) | System setting |
| Item opened or closed | Platform page transition | System setting |
| Rail paged | Animated scroll | System setting |
| Section changed | None, it's a jump between peers | None |
