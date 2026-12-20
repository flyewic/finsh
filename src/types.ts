// View models the screens draw. Field names follow `finsh_core::MediaItem` in
// camelCase, so the fixtures can be swapped for bridge data.

export type MediaKind = "movie" | "series" | "album";

/** Stand-in artwork colors, drawn until (or instead of) the server's images. */
export interface Art {
  base: string;
  glow: string;
  /** Where the glow sits, in percent of the frame. */
  x: number;
  y: number;
}

export interface Episode {
  id: string;
  number: number;
  title: string;
  overview: string;
  runtimeMs: number;
  resumeMs: number;
  played: boolean;
}

export interface Season {
  number: number;
  episodes: Episode[];
}

export interface Track {
  number: number;
  title: string;
  runtimeMs: number;
}

export interface MediaItem {
  id: string;
  kind: MediaKind;
  title: string;
  /** Creator line: director, network or artist. */
  subtitle: string;
  year: number;
  runtimeMs: number;
  resumeMs: number;
  played: boolean;
  officialRating?: string;
  communityRating?: number;
  genres: string[];
  overview: string;
  people: { name: string; role: string }[];
  /** ISO date the item joined the library. */
  addedAt: string;
  art: Art;
  posterUrl?: string;
  backdropUrl?: string;
  seasons?: Season[];
  tracks?: Track[];
}

/** An entry in Continue Watching or Next Up: a movie, or one episode of a series. */
export interface WatchEntry {
  id: string;
  item: MediaItem;
  season?: number;
  episode?: Episode;
}
