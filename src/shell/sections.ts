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

const home: SectionLink = { section: { name: "home" }, label: "Home", icon: "home" };
const search: SectionLink = { section: { name: "search" }, label: "Search", icon: "search" };
const settings: SectionLink = { section: { name: "settings" }, label: "Settings", icon: "settings" };

/** The server's libraries. Live TV has no screen yet. */
export function useLibraries() {
  const hub = Hub();
  return () => (hub?.() ?? { libraries: [] }).libraries.filter((library) => library.kind !== "live_tv");
}

/** The sidebar's rows: every library is one click away. */
export function useSidebarLinks() {
  const libraries = useLibraries();
  return (): SectionLink[] => [
    home,
    ...libraries().map(
      (library): SectionLink => ({
        section: { name: "library", id: library.id },
        label: library.name,
        icon: libraryIcon[library.kind],
      }),
    ),
    search,
    settings,
  ];
}

/** A phone's tabs: a server can have more libraries than a tab bar has room for. */
export const tabs: SectionLink[] = [
  home,
  { section: { name: "libraries" }, label: "Libraries", icon: "library" },
  search,
  settings,
];

export const linkKey = ({ section }: SectionLink) => (section.name === "library" ? `library:${section.id}` : section.name);
