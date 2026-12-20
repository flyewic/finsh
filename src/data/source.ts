import type {
  HomeHub,
  ItemDetail,
  ItemPage,
  ItemQuery,
  MediaItem,
  PlaybackEvent,
  PlaybackPlan,
  PlaybackReport,
} from "../types";

/** Where the screens get their data: the signed-in server, or the sample library. */
export interface Source {
  home(): Promise<HomeHub>;
  items(query: ItemQuery): Promise<ItemPage>;
  detail(id: string): Promise<ItemDetail>;
  seasons(seriesId: string): Promise<MediaItem[]>;
  episodes(seriesId: string, seasonId: string): Promise<MediaItem[]>;
  /** `undefined` indexes leave the choice to the server. */
  plan(itemId: string, startMs: number, audioIndex?: number, subtitleIndex?: number): Promise<PlaybackPlan>;
  report(event: PlaybackEvent, report: PlaybackReport): Promise<void>;
  /** A text subtitle track as WebVTT. */
  subtitles(plan: PlaybackPlan, trackIndex: number): Promise<string>;
}
