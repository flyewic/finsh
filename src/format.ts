import type { MediaItem } from "./types";

/** `2h 33m`, `52m`. */
export function runtime(ms: number): string {
  const minutes = Math.max(1, Math.round(ms / 60_000));
  const hours = Math.floor(minutes / 60);
  return hours ? `${hours}h ${minutes % 60}m` : `${minutes}m`;
}

/** `4:07`, `1:04:07`. */
export function clock(ms: number): string {
  const seconds = Math.max(0, Math.round(ms / 1000));
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  const tail = `${String(seconds % 60).padStart(2, "0")}`;
  return hours ? `${hours}:${String(minutes).padStart(2, "0")}:${tail}` : `${minutes}:${tail}`;
}

export const percent = (resumeMs: number, runtimeMs: number): number =>
  runtimeMs > 0 ? Math.min(100, (resumeMs / runtimeMs) * 100) : 0;

export const plural = (n: number, word: string): string => `${n} ${word}${n === 1 ? "" : "s"}`;

/** `S2 E2`. */
export const episodeCode = (item: MediaItem): string => `S${item.seasonNumber ?? "?"} E${item.episodeNumber ?? "?"}`;

/** The main line of a card: an episode goes by its series. */
export const cardTitle = (item: MediaItem): string =>
  item.kind === "episode" ? (item.subtitle ?? item.title) : item.title;

/** The second line of a card. */
export function cardSubtitle(item: MediaItem): string {
  if (item.kind === "episode") return `${episodeCode(item)} · ${item.title}`;
  if (item.kind === "album") return item.subtitle ?? "";
  return item.year ? String(item.year) : "";
}

/** `jellyfin.example.com` out of a server's address. */
export const host = (url: string): string => url.replace(/^https?:\/\//, "");

/** `512 B`, `12.4 KB`, `3.1 MB`. */
export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

/** True when `raw` parses as an `http:` or `https:` URL (or `https:` only when `httpsOnly` is set). */
export function isSafeHttpUrl(raw: string | null | undefined, opts?: { httpsOnly?: boolean }): boolean {
  if (!raw) return false;
  try {
    const { protocol } = new URL(raw);
    return opts?.httpsOnly ? protocol === "https:" : protocol === "http:" || protocol === "https:";
  } catch {
    return false;
  }
}
