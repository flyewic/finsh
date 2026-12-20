import { cleanup, computed, keymap, signal, Text, untracked, View } from "nsh";
import { Command, type CommandItem, Dialog } from "nsh/base";
import { errorText } from "../data/bridge";
import { createPager } from "../data/pager";
import { cardSubtitle, cardTitle, episodeCode, host } from "../format";
import { admin, isAdmin, seerrUser } from "../integrations";
import { chooseLayout, layoutChoice, layoutChoices } from "../layout";
import {
  Hub,
  invalidateData,
  leaveDemo,
  mode,
  openAccounts,
  openConnect,
  openDiscover,
  openItem,
  otherAccounts,
  openSearch,
  openSection,
  play,
  rootNav,
  signOut,
  swapTo,
} from "../store";
import type { MediaItem, MediaKind } from "../types";
import { Artwork } from "../ui/Artwork";
import { Icon, type IconName } from "../ui/Icon";
import { Spinner } from "../ui/Status";
import { adminLinks, discoverLinks, libraryIcon, useLibraries } from "./sections";

const TYPING_PAUSE_MS = 120;
const RESULTS = 8;
const RESUMES = 4;

const openSignal = signal(false);
export const paletteOpen = () => openSignal();
export const openPalette = () => openSignal.set(true);

interface Entry extends CommandItem {
  icon?: IconName;
  /** Drawn as a thumbnail, and what the play shortcut plays. */
  item?: MediaItem;
  detail?: string;
  run: () => unknown;
}

const kindName: Partial<Record<MediaKind, string>> = { movie: "Movie", series: "Show", album: "Album" };
const playable = (item?: MediaItem) => item?.kind === "movie" || item?.kind === "episode";

function Key(props: { label: string }) {
  return (
    <View class="h-5 min-w-5 items-center justify-center rounded-sm border border-border-strong bg-card px-1.5">
      <Text class="text-xs font-medium text-muted-foreground">{props.label}</Text>
    </View>
  );
}

function Hint(props: { keys: string; label: string }) {
  return (
    <View class="flex-row items-center gap-1.5">
      <Key label={props.keys} />
      <Text class="text-xs text-muted-foreground">{props.label}</Text>
    </View>
  );
}

/** Listed before the user types. */
const QUICK_ACCOUNTS = 3;

function Panel(props: { close: () => void }) {
  const hub = Hub()!;
  const libraries = useLibraries();
  const text = signal("");
  /** What the library is searched for: `text` once the typing pauses. */
  const query = signal("");
  const highlighted = signal<string | null>(null);
  const failure = signal("");
  let timer: ReturnType<typeof setTimeout> | undefined;
  cleanup(() => clearTimeout(timer));
  function change(value: string) {
    text.set(value);
    clearTimeout(timer);
    const next = value.trim();
    if (next) timer = setTimeout(() => query.set(next), TYPING_PAUSE_MS);
    else query.set("");
  }
  const pager = createPager(() => (query() ? { search: query(), sort: "title" } : null), RESULTS);

  const switches = computed(() =>
    otherAccounts().map(
      (saved, i): Entry => ({
        id: `account:${saved.id}`,
        group: "Accounts",
        label: `Switch to ${saved.name}`,
        detail: host(saved.serverUrl),
        keywords: ["account", "user", "profile", "swap"],
        icon: "users",
        shortcut: i === 0 ? "mod+shift+p" : undefined,
        run: () => swapTo(saved),
      }),
    ),
  );

  const commands = computed((): Entry[] => [
    ...(hub()?.continueWatching ?? []).slice(0, RESUMES).map(
      (item): Entry => ({
        id: `resume:${item.id}`,
        group: "Continue Watching",
        label: `Resume ${cardTitle(item)}`,
        detail: item.kind === "episode" ? episodeCode(item) : undefined,
        keywords: [item.title],
        item,
        run: () => play(item),
      }),
    ),
    { id: "home", group: "Go to", label: "Home", icon: "home", run: () => openSection({ name: "home" }) },
    {
      id: "favorites",
      group: "Go to",
      label: "Favorites",
      keywords: ["liked", "heart"],
      icon: "heart",
      run: () => openSection({ name: "favorites" }),
    },
    {
      id: "collections",
      group: "Go to",
      label: "Collections",
      keywords: ["box set", "playlists", "lists"],
      icon: "library",
      run: () => openSection({ name: "collections" }),
    },
    ...libraries().map(
      (library): Entry => ({
        id: `library:${library.id}`,
        group: "Go to",
        label: library.name,
        keywords: ["library"],
        icon: libraryIcon[library.kind],
        run: () => openSection({ name: "library", id: library.id }),
      }),
    ),
    ...discoverLinks().map(
      ({ section, label, icon }): Entry => ({
        id: "discover",
        group: "Go to",
        label,
        keywords: ["seerr", "request", "trending"],
        icon,
        run: () => openSection(section),
      }),
    ),
    ...adminLinks().map(
      ({ section, label, icon }): Entry => ({
        id: "admin",
        group: "Go to",
        label,
        keywords: ["dashboard", "server", "tasks", "plugins", "sessions"],
        icon,
        run: () => openSection(section),
      }),
    ),
    ...(isAdmin()
      ? [
          {
            id: "admin-scan",
            group: "Actions",
            label: "Scan All Libraries",
            keywords: ["admin", "refresh", "jellyfin", "scan"],
            icon: "refresh" as IconName,
            run: () => admin.refreshLibraries(),
          },
        ]
      : []),
    {
      id: "settings",
      group: "Go to",
      label: "Settings",
      keywords: ["account", "server", "version"],
      icon: "settings",
      shortcut: "mod+,",
      run: () => openSection({ name: "settings" }),
    },
    ...switches().slice(0, QUICK_ACCOUNTS),
    {
      id: "accounts",
      group: "Actions",
      label: "Switch Account",
      keywords: ["user", "profile", "server", "who"],
      icon: "users",
      run: () => openAccounts(),
    },
    {
      id: "refresh",
      group: "Actions",
      label: "Refresh",
      keywords: ["reload", "update"],
      icon: "refresh",
      shortcut: "mod+r",
      run: invalidateData,
    },
    mode() === "demo"
      ? { id: "leave", group: "Actions", label: "Leave Demo", keywords: ["sign in", "exit"], icon: "logOut", run: leaveDemo }
      : { id: "leave", group: "Actions", label: "Sign Out", keywords: ["log out", "exit"], icon: "logOut", run: signOut },
  ]);

  /** Too many to list before the user types. */
  const hidden = computed((): Entry[] => [
    ...switches().slice(QUICK_ACCOUNTS),
    { id: "add", group: "Accounts", label: "Add Account", keywords: ["server", "user", "sign"], icon: "plus", run: () => openConnect() },
    ...layoutChoices.map(({ value, label }): Entry => ({
      id: `layout:${value}`,
      group: "Layout",
      label: `${label} Layout`,
      keywords: ["view", "switch"],
      icon: layoutChoice() === value ? "check" : "layout",
      run: () => chooseLayout(value),
    })),
  ]);

  const searchable = computed(() =>
    [...commands(), ...hidden()].map((item) => ({
      entry: item,
      tokens: [item.label, ...(item.keywords ?? [])].join(" ").toLowerCase().split(/\s+/),
    })),
  );

  const entries = computed((): Entry[] => {
    const words = text().toLowerCase().split(/\s+/).filter(Boolean);
    if (!words.length) return commands();
    const matches = searchable()
      .filter(({ tokens }) => words.every((word) => tokens.some((candidate) => candidate.startsWith(word))))
      .map(({ entry: item }) => item);
    const found = pager.items().map(
      (item): Entry => ({
        id: `item:${item.id}`,
        group: "Library",
        label: cardTitle(item),
        detail: [kindName[item.kind], cardSubtitle(item)].filter(Boolean).join(" · "),
        item,
        run: () => openItem(item),
      }),
    );
    if (pager.total() > found.length) {
      found.push({
        id: "all",
        group: "Library",
        label: `See all ${pager.total()} results`,
        icon: "search",
        shortcut: "mod+f",
        run: () => openSearch(text().trim()),
      });
    }
    if (seerrUser()) {
      found.push({
        id: "seerr",
        group: "Seerr",
        label: `Look for “${text().trim()}” on Seerr`,
        icon: "compass",
        run: () => openDiscover(text().trim()),
      });
    }
    return [...matches, ...found];
  });
  const entryMap = computed(() => {
    const map = new Map<string, Entry>();
    for (const item of entries()) map.set(item.id, item);
    return map;
  });
  const entry = (id: string | null) => (id === null ? undefined : entryMap().get(id));
  const commandItems = computed(() =>
    entries().map(({ id, label, group, keywords, shortcut }) => ({ id, label, group, keywords, shortcut })),
  );
  const searching = () => text().trim() !== query() || pager.loading();

  async function choose(id: string) {
    const chosen = untracked(() => entry(id));
    if (!chosen) return;
    try {
      // What can fail runs with the palette open, so it can say so.
      const slow = id === "leave" || id === "admin-scan";
      if (slow) await chosen.run();
      props.close();
      if (!slow) chosen.run();
    } catch (error) {
      failure.set(errorText(error));
    }
  }

  const playHighlighted = () => {
    const item = entry(highlighted())?.item;
    if (!item || !playable(item)) return;
    props.close();
    play(item);
  };
  // Not Return with a modifier: the list takes every Return as a choice.
  keymap.bind("mod+o", playHighlighted);
  keymap.bind("mod+f", () => {
    const search = text().trim();
    props.close();
    openSearch(search);
  });

  return (
    <Command
      testID="palette"
      accessibilityLabel="Commands and library items"
      searchAccessibilityLabel="Search commands and your library"
      items={commandItems()}
      filterable={false}
      loading={searching()}
      query={text()}
      onQueryChange={(event) => change(event.query)}
      onHighlightChange={(event) => highlighted.set(event.highlighted)}
      onSelect={({ id }) => void choose(id)}
      onCancel={props.close}
      autoFocus
      placeholder="Search or run a command"
      separator={false}
      searchBarClass="h-13 flex-row items-center gap-3 border-b border-border-strong px-4"
      searchClass="flex-1 text-base text-foreground-strong placeholder:text-muted-foreground"
      listClass="max-h-[380px] p-2"
      itemClass="group min-h-11 rounded-md px-2 focus:bg-accent active:bg-border-strong pointer-fine:min-h-10"
      searchPrefix={<Icon name="search" />}
      searchSuffix={
        <If when={text().trim() && searching()}>
          <Spinner class="size-4" />
        </If>
      }
      renderGroup={(group) => (
        <Text class="px-2 pb-1 pt-3 text-xs font-semibold text-muted-foreground">{group.heading}</Text>
      )}
      renderItem={(row) => {
        const shown = untracked(() => entry(row.id));
        return (
          <View class="min-h-10 flex-1 flex-row items-center gap-3 py-1">
            <View class="w-7 items-center">
              <If when={shown?.item} else={<Icon name={shown?.icon ?? "search"} class="group-focus:tint-foreground-strong" />}>
                {(item) => (
                  <Artwork
                    art={item().art}
                    url={item().posterUrl ?? item().wideUrl}
                    class={`w-7 rounded-sm ${item().kind === "album" ? "h-7" : "h-9"}`}
                  />
                )}
              </If>
            </View>
            <Text class="shrink truncate text-sm font-medium text-foreground group-focus:text-foreground-strong">
              {row.label}
            </Text>
            <Text class="min-w-0 flex-1 truncate text-xs text-muted-foreground">{shown?.detail ?? ""}</Text>
            <If when={row.shortcutLabel}>{(label) => <Key label={label()} />}</If>
          </View>
        );
      }}
      empty={
        <View class="items-center px-4 py-10">
          <Text class="text-center text-sm text-muted-foreground">
            {pager.error() ? errorText(pager.error()) : `Nothing matches “${text().trim()}”.`}
          </Text>
        </View>
      }
      footer={
        <View class="h-10 flex-row items-center gap-4 border-t border-border-strong px-4">
          <If
            when={failure()}
            else={
              <>
                <Hint keys="↵" label="Open" />
                <If when={playable(entry(highlighted())?.item)}>
                  <Hint keys={keymap.label("mod+o")} label="Play" />
                </If>
                <Hint keys="Esc" label="Close" />
              </>
            }
          >
            {(message) => (
              <Text role="alert" class="text-xs text-destructive">
                {message()}
              </Text>
            )}
          </If>
        </View>
      }
    />
  );
}

/** Ctrl+P: actions, places and every item on the server behind one field. */
export function Palette() {
  // The shell stays mounted under the player, which has shortcuts of its own.
  const show = () => {
    if (rootNav.routes().length === 1) openSignal.update((open) => !open);
  };
  keymap.bind("mod+p", show);
  keymap.bind("mod+k", show);
  const close = () => openSignal.set(false);
  return (
    <Dialog
      open={openSignal()}
      animation="fade"
      accessibilityLabel="Command palette"
      onOpenChange={({ open }) => openSignal.set(open)}
      backdropClass="bg-black/60"
      class="mx-auto mt-24 w-[92%] max-w-[640px] overflow-hidden rounded-xl border border-border-strong bg-popover shadow-2xl"
    >
      <If when={openSignal()}>
        <Panel close={close} />
      </If>
    </Dialog>
  );
}
