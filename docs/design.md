# Finsh Design System

Dark only for now. The palette is Klang Dark, which is also the maintainer's KDE color scheme. Chrome stays quiet so artwork and progress carry the color.

## Where things live

- `src/theme.json`: color and radius tokens, loaded through `nsh.json` `"theme"`. Use them as classes (`bg-card`, `text-muted-foreground`).
- `src/theme.ts`: numbers that layout code computes with (breakpoint, insets, card widths, aspect ratios).
- `src/ui/`: styled controls over `nsh/base`. Screens use these and don't import `nsh/base` controls for anything a `src/ui` control covers.
- `src/screens/`, `src/shell/`: screens, and the navigation around them.
- `src/fixtures.ts`: the demo library. `src/types.ts` holds the shapes the bridge has to fill.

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

## Type, spacing, shape

- System font. 12 for captions, 14 for controls and lists, 16 for body text, 18 for section titles, 24 and up for page and hero titles.
- Display sizes (30 and up) need `leading-tight`. Without it descenders are clipped.
- Spacing is in steps of 4. Page inset is 32, or 16 below 768.
- Radius: 4 for pills and segments, 6 for controls, 8 for cards and panels.
- Borders are 1pt. Only popups get a shadow.

## Cards

| Shape | Ratio | Used for |
|---|---|---|
| Poster | 2:3 | Movies, shows |
| Wide | 16:9 | Continue Watching, Next Up, episodes |
| Square | 1:1 | Albums |

`Artwork` shows the server image when the item has a URL, and a gradient from the item's `art` colors when it doesn't. Progress is a 4pt bar inset from the bottom edge. Watched items get a check, so state never depends on color alone.

## Layout

- 768 and wider: 216pt sidebar with all six sections.
- Narrower: bottom tab bar with Home, Movies, Shows, Music and Search. Settings opens from the gear on Home.
- Desktop windows hide the system title bar. `WindowBar` takes its place, moves the window, and holds the Back button.
- Phones put Back over the hero, below the status bar.
- Touch targets are 44pt or taller. With a mouse, controls shrink to about 36pt.

## Keyboard

`mod+1` to `mod+5` open the first five sections, `mod+k` opens Search and `mod+,` opens Settings. Escape goes back.

## Motion

| Change | Motion | Reduced motion |
|---|---|---|
| Button or card pressed | Scales to 0.97 in 150ms | No scaling |
| Nav item hovered | Background fades in 100ms | Same |
| Segment or tab selected | Indicator slides (`nsh/base`) | System setting |
| Item opened or closed | Platform page transition | System setting |
| Rail paged | Animated scroll | System setting |
| Section changed | None, it's a jump between peers | None |
