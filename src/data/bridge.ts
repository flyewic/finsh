// The one place that knows the bridge's wire format: JSON envelopes of snake_case structs.
import { platform } from "nsh";
import type { FinshSession } from "finsh-native";
import type {
  Art,
  HomeHub,
  ItemDetail,
  LibraryView,
  MediaItem,
  MediaKind,
  PlaybackPlan,
  PlaybackReport,
  PlayMethod,
  Sort,
  Track,
} from "../types";
import type { Source } from "./source";

type Maybe<T> = T | null | undefined;

interface WireItem {
  id: string;
  title: string;
  subtitle: Maybe<string>;
  kind: MediaKind;
  year: Maybe<number>;
  runtime_ms: Maybe<number>;
  resume_ms: number;
  played: boolean;
  unplayed_count: Maybe<number>;
  season_number: Maybe<number>;
  episode_number: Maybe<number>;
  primary_image_tag: Maybe<string>;
  backdrop_image_tag: Maybe<string>;
}

interface WireTrack {
  index: number;
  title: string;
  language: Maybe<string>;
  codec: string;
  is_default: boolean;
}

interface WireDetail {
  item: WireItem;
  overview: Maybe<string>;
  tagline: Maybe<string>;
  official_rating: Maybe<string>;
  community_rating: Maybe<number>;
  critic_rating: Maybe<number>;
  genres: string[];
  studios: string[];
  people: { id: string; name: string; role: Maybe<string>; kind: string; primary_image_tag: Maybe<string> }[];
  audio_tracks: WireTrack[];
  subtitle_tracks: WireTrack[];
}

interface WireHub {
  libraries: LibraryView[];
  continue_watching: WireItem[];
  next_up: WireItem[];
  recently_added: WireItem[];
}

interface WirePlan {
  item_id: string;
  play_session_id: string;
  media_source_id: string;
  play_method: PlayMethod;
  stream_url: string;
  duration_ms: number;
  audio_tracks: WireTrack[];
  subtitle_tracks: WireTrack[];
}

export interface QuickConnectState {
  secret: string;
  code: string;
  authenticated: boolean;
}

/** A failed bridge call. `message` is fit to show. */
export class BridgeError extends Error {
  constructor(
    message: string,
    /** The error as the engine worded it. */
    readonly detail: string,
  ) {
    super(message);
  }
}

/** The text for an error that reached the UI. */
export const errorText = (error: unknown): string =>
  error instanceof BridgeError ? error.message : "Something went wrong. Try again.";

function describe(detail: string): string {
  if (detail === "authentication failed" || detail === "not signed in") {
    return "The server no longer accepts this sign-in. Sign out and sign in again.";
  }
  if (detail.startsWith("network error")) return "Couldn't reach the server. Check the address and your connection.";
  if (detail.startsWith("protocol error: HTTP 404")) return "The server couldn't find that.";
  if (detail.startsWith("protocol error")) return "The server sent an answer Finsh doesn't understand.";
  if (detail.includes("wasm32")) return "Connecting to a server isn't available in the browser yet.";
  return "Something went wrong. Try again.";
}

/**
 * `JSON.parse` for numbers with a fraction. Under GTK the runtime's parser expects the
 * locale's decimal mark, so `8.5` reads as 8 where that's a comma. `85e-1` reads right anywhere.
 */
const parseJson = (json: string): unknown =>
  JSON.parse(
    json.replace(/"(?:[^"\\]|\\.)*"|(-?\d+)\.(\d+)(?:[eE]([+-]?\d+))?/g, (token, whole, fraction, exponent) =>
      token.startsWith('"') ? token : `${Number(whole + fraction)}e${Number(exponent ?? 0) - fraction.length}`,
    ),
  );

/** Unwraps `{ ok: "true", data } | { ok: "false", error }`. */
export function decode<T>(json: string): T {
  const envelope = parseJson(json) as { ok: "true"; data: T } | { ok: "false"; error: string };
  if (envelope.ok === "true") return envelope.data;
  throw new BridgeError(describe(envelope.error), envelope.error);
}

export const call = async <T>(request: Promise<string>): Promise<T> => decode<T>(await request);

const PALETTE: [base: string, glow: string][] = [
  ["#10233f", "#5197ed"],
  ["#13343d", "#5eaab5"],
  ["#3a2a12", "#e6b04f"],
  ["#2e2148", "#b08ed8"],
  ["#1b2a20", "#7fae86"],
  ["#3d1c18", "#d9774f"],
];

/** Stable stand-in colors for an item the server has no picture of. */
export function artFor(id: string): Art {
  let hash = 0;
  for (const char of id) hash = (hash * 31 + char.codePointAt(0)!) >>> 0;
  const [base, glow] = PALETTE[hash % PALETTE.length]!;
  return { base, glow, x: 25 + (hash % 50), y: 20 + ((hash >>> 8) % 40) };
}

export interface ImageUrls {
  primary(id: string, tag: string, maxWidth: number): string;
  backdrop(id: string, tag: string, maxWidth: number): string;
}

const POSTER_WIDTH = 480;
const WIDE_WIDTH = 1280;
const AVATAR_WIDTH = 160;

export function toItem(wire: WireItem, images: ImageUrls): MediaItem {
  const primary = wire.primary_image_tag
    ? images.primary(wire.id, wire.primary_image_tag, POSTER_WIDTH)
    : undefined;
  const backdrop = wire.backdrop_image_tag
    ? images.backdrop(wire.id, wire.backdrop_image_tag, WIDE_WIDTH)
    : undefined;
  return {
    id: wire.id,
    kind: wire.kind,
    title: wire.title,
    subtitle: wire.subtitle ?? undefined,
    year: wire.year ?? undefined,
    runtimeMs: wire.runtime_ms ?? 0,
    resumeMs: wire.resume_ms,
    played: wire.played,
    unplayedCount: wire.unplayed_count ?? undefined,
    seasonNumber: wire.season_number ?? undefined,
    episodeNumber: wire.episode_number ?? undefined,
    art: artFor(wire.id),
    posterUrl: primary,
    wideUrl: wire.kind === "episode" ? (primary ?? backdrop) : backdrop,
  };
}

const toTrack = (wire: WireTrack): Track => ({
  index: wire.index,
  title: wire.title,
  language: wire.language ?? undefined,
  codec: wire.codec,
  isDefault: wire.is_default,
});

export const toDetail = (wire: WireDetail, images: ImageUrls): ItemDetail => ({
  ...toItem(wire.item, images),
  overview: wire.overview ?? undefined,
  tagline: wire.tagline ?? undefined,
  officialRating: wire.official_rating ?? undefined,
  communityRating: wire.community_rating ?? undefined,
  criticRating: wire.critic_rating ?? undefined,
  genres: wire.genres,
  studios: wire.studios,
  people: wire.people.map((person) => ({
    id: person.id,
    name: person.name,
    role: person.role || person.kind,
    kind: person.kind,
    imageUrl: person.primary_image_tag
      ? images.primary(person.id, person.primary_image_tag, AVATAR_WIDTH)
      : undefined,
  })),
  audioTracks: wire.audio_tracks.map(toTrack),
  subtitleTracks: wire.subtitle_tracks.map(toTrack),
});

export const toPlan = (wire: WirePlan): PlaybackPlan => ({
  itemId: wire.item_id,
  playSessionId: wire.play_session_id,
  mediaSourceId: wire.media_source_id,
  playMethod: wire.play_method,
  streamUrl: wire.stream_url,
  durationMs: wire.duration_ms,
  audioTracks: wire.audio_tracks.map(toTrack),
  subtitleTracks: wire.subtitle_tracks.map(toTrack),
});

/** A `finsh_core::PlaybackReport`. Its positions are whole milliseconds. */
export const reportJson = ({ plan, positionMs, isPaused, audioIndex, subtitleIndex }: PlaybackReport): string =>
  JSON.stringify({
    item_id: plan.itemId,
    media_source_id: plan.mediaSourceId,
    play_session_id: plan.playSessionId,
    play_method: plan.playMethod,
    position_ms: Math.max(0, Math.round(positionMs)),
    is_paused: isPaused,
    audio_stream_index: audioIndex,
    subtitle_stream_index: subtitleIndex,
  });

const SORTS: Record<Sort, [by: string, order: "asc" | "desc"]> = {
  added: ["date_created", "desc"],
  title: ["name", "asc"],
  year: ["premiere_date", "desc"],
  rating: ["community_rating", "desc"],
};

const HOME_ROW_LIMIT = 20;

/** The server's data through `session`, which must be signed in and idle. */
export function liveSource(session: FinshSession): Source {
  // The URL getters wait for the engine, which a request holds until it ends. So
  // each is called once, now, with stand-ins that are replaced per image.
  const ID = "FINSHID";
  const TAG = "FINSHTAG";
  const WIDTH = 987654321;
  const INDEX = 987654321;
  const primary = session.primaryImageUrl(ID, TAG, WIDTH);
  const backdrop = session.backdropImageUrl(ID, TAG, WIDTH);
  const subtitle = session.subtitleUrl(ID, TAG, INDEX, "vtt");
  const fill = (template: string, id: string, tag: string, number: number) =>
    template
      .replace(ID, () => id)
      .replace(TAG, () => encodeURIComponent(tag))
      .replace(String(WIDTH), String(number));
  const images: ImageUrls = {
    primary: (id, tag, width) => fill(primary, id, tag, width),
    backdrop: (id, tag, width) => fill(backdrop, id, tag, width),
  };
  const item = (wire: WireItem) => toItem(wire, images);

  return {
    async home(): Promise<HomeHub> {
      const hub = await call<WireHub>(session.loadHomeHubJson(HOME_ROW_LIMIT));
      return {
        libraries: hub.libraries,
        continueWatching: hub.continue_watching.map(item),
        nextUp: hub.next_up.map(item),
        recentlyAdded: hub.recently_added.map(item),
      };
    },
    async items({ parentId = "", search = "", sort, start, limit }) {
      const [by, order] = SORTS[sort];
      const page = await call<{ items: WireItem[]; total_count: number }>(
        session.queryItemsJson(parentId, search, by, order, start, limit),
      );
      return { items: page.items.map(item), total: page.total_count };
    },
    detail: async (id) => toDetail(await call<WireDetail>(session.getItemDetailJson(id)), images),
    seasons: async (id) => (await call<WireItem[]>(session.getSeasonsJson(id))).map(item),
    episodes: async (id, seasonId) => (await call<WireItem[]>(session.getEpisodesJson(id, seasonId))).map(item),
    plan: async (id, startMs, audioIndex = -1, subtitleIndex = -1) =>
      toPlan(
        await call<WirePlan>(session.resolvePlaybackJson(id, platform.os, startMs, audioIndex, subtitleIndex)),
      ),
    async report(event, report) {
      await call(session.reportPlaybackJson(event, reportJson(report)));
    },
    async subtitles(plan, index) {
      const response = await fetch(fill(subtitle, plan.itemId, plan.mediaSourceId, index));
      if (!response.ok) throw new Error(`Subtitles answered ${response.status}`);
      return response.text();
    },
  };
}
