import { computed } from "nsh";
import { isAdmin, seerrUser } from "../integrations";
import { accounts, Hub, isActive, mode, type Section, username } from "../store";
import type { LibraryKind } from "../types";
import type { IconName } from "../ui/Icon";

export interface SectionLink {
  section: Section;
  label: string;
  icon: IconName;
  keywords?: string[];
  shortcut?: string;
}

export const libraryIcon: Record<LibraryKind, IconName> = {
  movies: "film",
  shows: "tv",
  music: "music",
  live_tv: "tv",
  other: "library",
};

export const home: SectionLink = { section: { name: "home" }, label: "Home", icon: "home" };
export const favorites: SectionLink = {
  section: { name: "favorites" },
  label: "Favorites",
  icon: "heart",
  keywords: ["liked", "heart"],
};
export const collections: SectionLink = {
  section: { name: "collections" },
  label: "Collections",
  icon: "library",
  keywords: ["box set", "playlists", "lists"],
};
export const search: SectionLink = { section: { name: "search" }, label: "Search", icon: "search" };
export const settings: SectionLink = {
  section: { name: "settings" },
  label: "Settings",
  icon: "settings",
  keywords: ["account", "server", "version"],
  shortcut: "mod+,",
};

const discover: SectionLink = {
  section: { name: "discover" },
  label: "Discover",
  icon: "compass",
  keywords: ["seerr", "request", "trending"],
};
const adminSection: SectionLink = {
  section: { name: "admin" },
  label: "Admin",
  icon: "layout",
  keywords: ["dashboard", "server", "tasks", "plugins", "sessions"],
};
/** Discover, for accounts with Seerr. */
export const discoverLinks = () => (seerrUser() ? [discover] : []);
/** Admin dashboard, for Jellyfin server administrators. */
export const adminLinks = () => (isAdmin() ? [adminSection] : []);

/** The server's libraries. Live TV has no screen yet. */
export function useLibraries() {
  const hub = Hub();
  return computed(() => (hub?.() ?? { libraries: [] }).libraries.filter((library) => library.kind !== "live_tv"));
}

export function useLibraryLinks() {
  const libraries = useLibraries();
  return computed(() =>
    libraries().map(
      (library): SectionLink => ({
        section: { name: "library", id: library.id },
        label: library.name,
        icon: libraryIcon[library.kind],
        keywords: ["library"],
      }),
    ),
  );
}

export interface SectionGroups {
  primary: [SectionLink, ...SectionLink[]];
  libraries: SectionLink[];
  server: SectionLink[];
}

/** Shared section groups so Sidebar, NavRail, TopNav, and Palette stay in sync. */
export function useSectionGroups() {
  const libraries = useLibraryLinks();
  return computed(
    (): SectionGroups => ({
      primary: [home, favorites, collections, ...discoverLinks()],
      libraries: libraries(),
      server: adminLinks(),
    }),
  );
}

export interface NavSectionOptions {
  includeSearch?: boolean;
  includeSettings?: boolean;
  librariesFirst?: boolean;
}

/** Flat list of reachable sections built from `useSectionGroups()`. */
export function useNavSections(options: NavSectionOptions = {}) {
  const groups = useSectionGroups();
  return computed((): SectionLink[] => {
    const { primary, libraries, server } = groups();
    const [first, ...restPrimary] = primary;
    const list = options.librariesFirst
      ? [first, ...libraries, ...restPrimary, ...server]
      : options.includeSearch
        ? [first, search, ...restPrimary, ...libraries, ...server]
        : [...primary, ...libraries, ...server];
    if (options.librariesFirst && options.includeSearch) list.push(search);
    if (options.includeSettings) list.push(settings);
    return list;
  });
}

/** A phone's tabs: a server can have more libraries than a tab bar has room for. */
export const tabs = (): SectionLink[] => [
  home,
  { section: { name: "libraries" }, label: "Libraries", icon: "library" },
  ...discoverLinks(),
  ...adminLinks(),
  search,
  settings,
];

export const linkKey = ({ section }: SectionLink) => (section.name === "library" ? `library:${section.id}` : section.name);

/** Display name for the active account. */
export const accountDisplayName = () => (mode() === "demo" ? "Demo Preview" : username());

/** Avatar URL for the active account, if saved and signed in. */
export const activeAvatarUrl = () => accounts().find(isActive)?.avatarUrl;
