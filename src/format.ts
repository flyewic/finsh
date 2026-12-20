import type { MediaItem, WatchEntry } from "./types";

/** `2h 33m`, `52m`. */
export function runtime(ms: number): string {
  const minutes = Math.max(1, Math.round(ms / 60_000));
  const hours = Math.floor(minutes / 60);
  return hours ? `${hours}h ${minutes % 60}m` : `${minutes}m`;
}

/** `4:07`. */
export function trackTime(ms: number): string {
  const seconds = Math.round(ms / 1000);
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
}

export const percent = (resumeMs: number, runtimeMs: number): number =>
  runtimeMs > 0 ? Math.min(100, (resumeMs / runtimeMs) * 100) : 0;

export const plural = (n: number, word: string): string => `${n} ${word}${n === 1 ? "" : "s"}`;

/** The second line of a poster card. */
export const cardSubtitle = (item: MediaItem): string =>
  item.kind === "album" ? item.subtitle : String(item.year);

/** `S2 E2 · Noise Floor` for an episode, else the year. */
export const entrySubtitle = (entry: WatchEntry): string =>
  entry.episode
    ? `S${entry.season} E${entry.episode.number} · ${entry.episode.title}`
    : String(entry.item.year);
