import type {
  CacheStats,
  HomeHub,
  ItemDetail,
  ItemPage,
  ItemQuery,
  MediaItem,
  PlaybackEvent,
  PlaybackPlan,
  PlaybackReport,
  Segment,
  Trickplay,
} from "../types";

/** Where the screens get their data: the signed-in server, or the sample library. */
export interface Source {
  home(): Promise<HomeHub>;
  cachedHome?(): Promise<HomeHub | null>;
  items(query: ItemQuery): Promise<ItemPage>;
  cachedItems?(query: ItemQuery): Promise<ItemPage | null>;
  detail(id: string): Promise<ItemDetail>;
  cachedDetail?(id: string): Promise<ItemDetail | null>;
  seasons(seriesId: string): Promise<MediaItem[]>;
  cachedSeasons?(seriesId: string): Promise<MediaItem[] | null>;
  episodes(seriesId: string, seasonId: string): Promise<MediaItem[]>;
  cachedEpisodes?(seriesId: string, seasonId: string): Promise<MediaItem[] | null>;
  cachedSearch?(query: string, limit?: number): Promise<MediaItem[]>;
  cacheStats?(): Promise<CacheStats>;
  clearCache?(): Promise<void>;
  setPlayed(id: string, played: boolean): Promise<void>;
  setFavorite(id: string, favorite: boolean): Promise<void>;
  createPlaylist(name: string, itemIds: string[]): Promise<string>;
  addToPlaylist(playlistId: string, itemIds: string[]): Promise<void>;
  similar(id: string): Promise<MediaItem[]>;
  /** What a person worked on. */
  personItems(personId: string): Promise<MediaItem[]>;
  segments(id: string): Promise<Segment[]>;
  /**
   * An `undefined` audio track leaves the choice to the server. `burnIn` is the
   * subtitle track it should draw into the video, `null` for none.
   * `maxBitrateBps` caps stream bitrate (`undefined` = Auto/Original).
   */
  plan(
    itemId: string,
    startMs: number,
    audioIndex: number | undefined,
    burnIn: number | null,
    maxBitrateBps?: number,
  ): Promise<PlaybackPlan>;
  report(event: PlaybackEvent, report: PlaybackReport): Promise<void>;
  /** The address of a sheet of preview pictures. */
  previewSheet(itemId: string, trickplay: Trickplay, sheet: number): string;
  /** A text subtitle track as WebVTT. */
  subtitles(plan: PlaybackPlan, trackIndex: number, signal?: AbortSignal): Promise<string>;
  /** Direct/transcoded universal audio stream URL for a track. */
  audioUrl(itemId: string): string;
}
