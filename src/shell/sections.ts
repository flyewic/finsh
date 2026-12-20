import type { Section } from "../store";
import type { IconName } from "../ui/Icon";

export const sections: { id: Section; label: string; icon: IconName }[] = [
  { id: "home", label: "Home", icon: "home" },
  { id: "movies", label: "Movies", icon: "film" },
  { id: "shows", label: "Shows", icon: "tv" },
  { id: "music", label: "Music", icon: "music" },
  { id: "search", label: "Search", icon: "search" },
  { id: "settings", label: "Settings", icon: "settings" },
];
