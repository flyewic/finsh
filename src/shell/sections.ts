import { computed } from "nsh";
import { isAdmin, seerrUser } from "../integrations";
import { Hub, type Section } from "../store";
import type { LibraryKind } from "../types";
import type { IconName } from "../ui/Icon";

export interface SectionLink {
  section: Section;
  label: string;
  icon: IconName;
}

export const libraryIcon: Record<LibraryKind, IconName> = {
  movies: "film",
  shows: "tv",
  music: "music",
  live_tv: "tv",
  other: "library",
};

export const home: SectionLink = { section: { name: "home" }, label: "Home", icon: "home" };
export const favorites: SectionLink = { section: { name: "favorites" }, label: "Favorites", icon: "heart" };
export const collections: SectionLink = { section: { name: "collections" }, label: "Collections", icon: "library" };
export const search: SectionLink = { section: { name: "search" }, label: "Search", icon: "search" };
export const settings: SectionLink = { section: { name: "settings" }, label: "Settings", icon: "settings" };

const discover: SectionLink = { section: { name: "discover" }, label: "Discover", icon: "compass" };
const adminSection: SectionLink = { section: { name: "admin" }, label: "Admin", icon: "layout" };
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
      }),
    ),
  );
}

/** A phone's tabs: a server can have more libraries than a tab bar has room for. */
export const tabs = (): SectionLink[] => [
  home,
  { section: { name: "libraries" }, label: "Libraries", icon: "library" },
  ...discoverLinks(),
  search,
  settings,
];

export const linkKey = ({ section }: SectionLink) => (section.name === "library" ? `library:${section.id}` : section.name);
