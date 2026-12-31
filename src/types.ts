// View models the screens draw. Field names follow the `finsh_core` structs in
// camelCase. `data/bridge.ts` maps server data to them, `data/demo.ts` the sample library.

export type Maybe<T> = T | null | undefined;

export type MediaKind = "movie" | "series" | "season" | "episode" | "album" | "audio" | "box_set" | "playlist" | "other";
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
  isFavorite: boolean;
  unplayedCount?: number;
  /** The series a season or an episode belongs to. */
  seriesId?: string;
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
  isExternal?: boolean;
}

/** Someone who can sign in on a server, as its sign-in page lists them. */
export interface PublicUser {
  id: string;
  name: string;
  avatarUrl?: string;
  hasPassword: boolean;
}

/** A saved sign-in. Switching to it needs no password. */
export interface SavedAccount {
  /** Unique across servers. */
  id: string;
  serverId: string;
  userId: string;
  name: string;
  serverUrl: string;
  avatarUrl?: string;
}

export type SegmentKind = "intro" | "outro" | "recap" | "preview" | "commercial" | "unknown";

/** A stretch of a video people tend to skip. */
export interface Segment {
  kind: SegmentKind;
  startMs: number;
  endMs: number;
}

/** A named point in a video. */
export interface Chapter {
  name: string;
  startMs: number;
}

/** Sheets of small pictures from a video, one every `intervalMs`. Sizes are one picture's, in pixels. */
export interface Trickplay {
  mediaSourceId: string;
  width: number;
  height: number;
  /** Per sheet. */
  columns: number;
  rows: number;
  count: number;
  intervalMs: number;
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
  chapters: Chapter[];
  /** Pages about it elsewhere. */
  links: { label: string; url: string }[];
  /** Its ids in other databases, under the names the server gives them. */
  providerIds: Record<string, string>;
  trickplay?: Trickplay;
}

/** Scores from other sites, written the way each does. */
export type Ratings = { site: string; score: string }[];

export type SeerrKind = "movie" | "tv";
export type SeerrStatus = "unknown" | "pending" | "processing" | "partially_available" | "available" | "declined";

/** A movie or show Seerr knows, in the library or not. */
export interface SeerrTitle {
  id: string;
  tmdbId: number;
  kind: SeerrKind;
  title: string;
  year?: number;
  overview?: string;
  posterUrl?: string;
  /** Out of 10. */
  rating?: number;
  status: SeerrStatus;
  art: Art;
}

export interface SeerrSeason {
  number: number;
  name: string;
  episodes?: number;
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
  /** Each library's newest items. */
  latest: { library: LibraryView; items: MediaItem[] }[];
}

export type Sort = "added" | "title" | "year" | "rating";

export type Watched = "all" | "watched" | "unwatched";

export interface ItemQuery {
  parentId?: string;
  search?: string;
  /** What to list. Movies, series and albums by default. */
  kinds?: MediaKind[];
  genre?: string;
  watched?: Watched;
  favorites?: boolean;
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
  /** Often empty: servers may only list chapters on the item. */
  chapters: Chapter[];
  sourceWidth?: number;
  sourceHeight?: number;
  sourceBitrateBps?: number;
}

export interface PlaybackReport {
  plan: PlaybackPlan;
  positionMs: number;
  isPaused: boolean;
  audioIndex: number | null;
  subtitleIndex: number | null;
}

export type PlaybackEvent = "start" | "progress" | "stopped";

export interface CacheStats {
  itemCount: number;
  detailCount: number;
  imageCount: number;
  imageBytes: number;
}
