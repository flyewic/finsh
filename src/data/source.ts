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
  /**
   * An `undefined` audio track leaves the choice to the server. `burnIn` is the
   * subtitle track it should draw into the video, `null` for none.
   */
  plan(itemId: string, startMs: number, audioIndex: number | undefined, burnIn: number | null): Promise<PlaybackPlan>;
  report(event: PlaybackEvent, report: PlaybackReport): Promise<void>;
  /** A text subtitle track as WebVTT. */
  subtitles(plan: PlaybackPlan, trackIndex: number): Promise<string>;
}
