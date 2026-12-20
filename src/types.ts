// View models the screens draw. Field names follow the `finsh_core` structs in
// camelCase. `data/bridge.ts` maps server data to them, `data/demo.ts` the sample library.

export type MediaKind = "movie" | "series" | "season" | "episode" | "album" | "audio" | "other";
export type LibraryKind = "movies" | "shows" | "music" | "live_tv" | "other";

/** Stand-in artwork colors, drawn until (or instead of) the server's images. */
export interface Art {
  base: string;
  glow: string;
  /** Where the glow sits, in percent of the frame. */
  x: number;
  y: number;
}

export interface MediaItem {
  id: string;
  kind: MediaKind;
  title: string;
  /** The series an episode belongs to, else a creator or the year. */
  subtitle?: string;
  year?: number;
  runtimeMs: number;
  resumeMs: number;
  played: boolean;
  unplayedCount?: number;
  seasonNumber?: number;
  episodeNumber?: number;
  overview?: string;
  art: Art;
  /** 2:3, or square for albums. */
  posterUrl?: string;
  /** 16:9: an episode's still, anything else's backdrop. */
  wideUrl?: string;
}

export interface Person {
  id: string;
  name: string;
  /** The character, or the job for crew. */
  role: string;
  kind: string;
  imageUrl?: string;
}

export interface Track {
  index: number;
  title: string;
  language?: string;
  codec: string;
  isDefault: boolean;
}

export interface ItemDetail extends MediaItem {
  tagline?: string;
  officialRating?: string;
  /** Out of 10. */
  communityRating?: number;
  /** Out of 100. */
  criticRating?: number;
  genres: string[];
  studios: string[];
  people: Person[];
  audioTracks: Track[];
  subtitleTracks: Track[];
}

export interface LibraryView {
  id: string;
  name: string;
  kind: LibraryKind;
}

export interface HomeHub {
  libraries: LibraryView[];
  continueWatching: MediaItem[];
  nextUp: MediaItem[];
  recentlyAdded: MediaItem[];
}

export type Sort = "added" | "title" | "year" | "rating";

export interface ItemQuery {
  parentId?: string;
  search?: string;
  sort: Sort;
  start: number;
  limit: number;
}

export interface ItemPage {
  items: MediaItem[];
  total: number;
}

export type PlayMethod = "direct_play" | "direct_stream" | "transcode";

export interface PlaybackPlan {
  itemId: string;
  playSessionId: string;
  mediaSourceId: string;
  playMethod: PlayMethod;
  streamUrl: string;
  durationMs: number;
  audioTracks: Track[];
  subtitleTracks: Track[];
}

export interface PlaybackReport {
  plan: PlaybackPlan;
  positionMs: number;
  isPaused: boolean;
  audioIndex: number | null;
  subtitleIndex: number | null;
}

export type PlaybackEvent = "start" | "progress" | "stopped";
