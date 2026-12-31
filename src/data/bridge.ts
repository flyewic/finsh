// The one place that knows the bridge's wire format: JSON envelopes of snake_case structs.
import { platform } from "nsh";
import type { FinshSession } from "finsh-native";
import { useExternalMpv } from "../player/backend";
import { err, ok, type Result } from "../std";
import * as Res from "../std/result";
import type {
  Art,
  Chapter,
  HomeHub,
  ItemDetail,
  ItemQuery,
  LibraryView,
  Maybe,
  MediaItem,
  MediaKind,
  PlayMethod,
  PlaybackPlan,
  PlaybackReport,
  PublicUser,
  SavedAccount,
  SegmentKind,
  Sort,
  Track,
} from "../types";
import type { Source } from "./source";

interface WireItem {
  id: string;
  title: string;
  subtitle: Maybe<string>;
  kind: MediaKind;
  year: Maybe<number>;
  runtime_ms: Maybe<number>;
  resume_ms: number;
  played: boolean;
  is_favorite: boolean;
  unplayed_count: Maybe<number>;
  series_id: Maybe<string>;
  overview: Maybe<string>;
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

export interface WirePublicUser {
  id: string;
  name: string;
  primary_image_tag: Maybe<string>;
  has_password: boolean;
}

/** A `finsh_core::SessionSummary` too, which has no avatar. */
export interface WireAccount {
  server: { id: string; base_url: string };
  user_id: string;
  username: string;
  avatar_tag?: Maybe<string>;
}

interface WireChapter {
  name: string;
  start_ms: number;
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
  provider_ids: Record<string, string>;
  chapters: WireChapter[];
  trickplay?: Maybe<{
    media_source_id: string;
    width: number;
    height: number;
    tile_width: number;
    tile_height: number;
    thumbnail_count: number;
    interval_ms: number;
  }>;
}

interface WireHub {
  libraries: LibraryView[];
  continue_watching: WireItem[];
  next_up: WireItem[];
  latest_by_library: { library: LibraryView; items: WireItem[] }[];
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
  chapters: WireChapter[];
}

export interface QuickConnectState {
  secret: string;
  code: string;
  authenticated: boolean;
}

export type BridgeErrorCode =
  | "unauthorized"
  | "seerr_unauthorized"
  | "seerr_not_configured"
  | "seerr_network"
  | "seerr_conflict"
  | "seerr_forbidden"
  | "seerr_protocol"
  | "network"
  | "not_found"
  | "protocol"
  | "unsupported_platform"
  | "unknown";

/** A failed bridge call. `message` is fit to show; `code` is safe to branch on. */
export class BridgeError extends Error {
  constructor(
    message: string,
    /** The error as the engine worded it. */
    readonly detail: string,
    readonly code: BridgeErrorCode = classify(detail).code,
  ) {
    super(message);
  }
}

/** The text for an error that reached the UI. */
export const errorText = (error: unknown): string =>
  error instanceof BridgeError ? error.message : "Something went wrong. Try again.";

const FORBIDDEN = "seerr forbidden:";
function classify(detail: string): { readonly code: BridgeErrorCode; readonly message: string } {
  if (detail === "authentication failed" || detail === "not signed in") {
    return {
      code: "unauthorized",
      message: "The server no longer accepts this sign-in. Sign out and sign in again.",
    };
  }
  if (detail === "seerr authentication failed") {
    return {
      code: "seerr_unauthorized",
      message: "Seerr no longer accepts this sign-in. Connect it again in Settings.",
    };
  }
  if (detail === "seerr is not configured") {
    return { code: "seerr_not_configured", message: "Seerr isn't connected. Connect it in Settings." };
  }
  if (detail.startsWith("seerr network error")) {
    return { code: "seerr_network", message: "Couldn't reach Seerr. Check the address and your connection." };
  }
  if (detail.startsWith("seerr protocol error: HTTP 409")) {
    return { code: "seerr_conflict", message: "Someone already requested this." };
  }
  // Seerr says which limit or permission is in the way.
  if (detail.startsWith(FORBIDDEN)) {
    return {
      code: "seerr_forbidden",
      message: detail.slice(FORBIDDEN.length).trim() || "Your Seerr account isn't allowed to do that.",
    };
  }
  if (detail.startsWith("seerr")) {
    return { code: "seerr_protocol", message: "Seerr sent an answer Finsh doesn't understand." };
  }
  if (detail.startsWith("network error")) {
    return { code: "network", message: "Couldn't reach the server. Check the address and your connection." };
  }
  if (detail.startsWith("protocol error: HTTP 404")) {
    return { code: "not_found", message: "The server couldn't find that." };
  }
  if (detail.startsWith("protocol error")) {
    return { code: "protocol", message: "The server sent an answer Finsh doesn't understand." };
  }
  if (detail.includes("wasm32")) {
    return {
      code: "unsupported_platform",
      message: "Connecting to a server isn't available in the browser yet.",
    };
  }
  return { code: "unknown", message: "Something went wrong. Try again." };
}

const bridgeError = (detail: string, classifiedDetail = detail): BridgeError => {
  const { code, message } = classify(classifiedDetail);
  return new BridgeError(message, detail, code);
};

let misreadsFractionsCache: boolean | undefined;
/** Evaluated lazily once: GTK sets the locale as it starts, which may be after this file is read. */
const misreadsFractions = () => {
  if (misreadsFractionsCache !== undefined) return misreadsFractionsCache;
  if (platform.os !== "linux") {
    misreadsFractionsCache = false;
    return false;
  }
  try {
    misreadsFractionsCache = JSON.parse("1.5") !== 1.5;
  } catch {
    misreadsFractionsCache = true;
  }
  return misreadsFractionsCache;
};

const normalizeDigits = (whole: string, fraction: string): string => {
  const negative = whole.startsWith("-");
  const digits = (negative ? whole.slice(1) : whole) + fraction;
  const trimmed = digits.replace(/^0+/, "");
  if (!trimmed) return "0";
  return negative ? `-${trimmed}` : trimmed;
};

/** Rewrites JSON decimal numbers into integer+exponent form so locale-affected parsers read them. */
export const rewriteFractions = (json: string): string =>
  json.replace(/"(?:[^"\\]|\\.)*"|(-?\d+)\.(\d+)(?:[eE]([+-]?\d+))?/g, (token, whole: string, fraction: string, exponent?: string) =>
    token.startsWith('"') ? token : `${normalizeDigits(whole, fraction)}e${Number(exponent ?? 0) - fraction.length}`,
  );

/**
 * `JSON.parse` for numbers with a fraction. Under GTK the runtime's parser expects the
 * locale's decimal mark, so `8.5` reads as 8 where that's a comma. `85e-1` reads right anywhere.
 */
const parseJson = (json: string): unknown => JSON.parse(misreadsFractions() ? rewriteFractions(json) : json);

/** Decodes `{ ok: "true", data } | { ok: "false", error }` into a typed `Result`. */
export function decodeResult<T>(json: string): Result<T, BridgeError> {
  const parsed = Res.tryCatch(
    () => parseJson(json),
    () => bridgeError("invalid bridge envelope", "protocol error"),
  );
  if (!parsed.ok) return parsed;
  const envelope = parsed.value;
  if (typeof envelope !== "object" || envelope === null) {
    return err(bridgeError("invalid bridge envelope", "protocol error"));
  }
  const record = envelope as Record<string, unknown>;
  if (record.ok === "true") return ok(record.data as T);
  if (record.ok === "false" && typeof record.error === "string") {
    return err(bridgeError(record.error));
  }
  return err(bridgeError("invalid bridge envelope", "protocol error"));
}

/** Awaits a bridge call and decodes its JSON envelope into a `Result`. */
export const callResult = async <T>(request: Promise<string>): Promise<Result<T, BridgeError>> => {
  const raw = await Res.tryCatchAsync(
    () => request,
    (cause) =>
      cause instanceof BridgeError
        ? cause
        : bridgeError(cause instanceof Error ? cause.message : "bridge call failed", "unknown"),
  );
  return Res.andThen(raw, (json) => decodeResult<T>(json));
};

/** Unwraps `{ ok: "true", data } | { ok: "false", error }`. */
export function decode<T>(json: string): T {
  const result = decodeResult<T>(json);
  if (result.ok) return result.value;
  throw result.error;
}

export const call = async <T>(request: Promise<string>): Promise<T> => {
  const result = await callResult<T>(request);
  if (result.ok) return result.value;
  throw result.error;
};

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

const POSTER_WIDTH = 300;
const WIDE_WIDTH = 720;
const HERO_WIDTH = 1280;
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
    isFavorite: wire.is_favorite,
    unplayedCount: wire.unplayed_count ?? undefined,
    seriesId: wire.series_id ?? undefined,
    overview: wire.overview ?? undefined,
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

const toChapter = (wire: WireChapter): Chapter => ({ name: wire.name, startMs: wire.start_ms });

export const toDetail = (wire: WireDetail, images: ImageUrls): ItemDetail => {
  const base = toItem(wire.item, images);
  return {
    ...base,
    wideUrl: wire.item.backdrop_image_tag
      ? images.backdrop(wire.item.id, wire.item.backdrop_image_tag, HERO_WIDTH)
      : base.wideUrl,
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
  chapters: wire.chapters.map(toChapter),
  links: databaseLinks(wire.item.kind, wire.provider_ids),
  providerIds: wire.provider_ids,
  trickplay: wire.trickplay
    ? {
        mediaSourceId: wire.trickplay.media_source_id,
        width: wire.trickplay.width,
        height: wire.trickplay.height,
        columns: wire.trickplay.tile_width,
        rows: wire.trickplay.tile_height,
        count: wire.trickplay.thumbnail_count,
        intervalMs: wire.trickplay.interval_ms,
      }
    : undefined,
  };
};

export const toPlan = (wire: WirePlan): PlaybackPlan => ({
  itemId: wire.item_id,
  playSessionId: wire.play_session_id,
  mediaSourceId: wire.media_source_id,
  playMethod: wire.play_method,
  streamUrl: wire.stream_url,
  durationMs: wire.duration_ms,
  audioTracks: wire.audio_tracks.map(toTrack),
  subtitleTracks: wire.subtitle_tracks.map(toTrack),
  chapters: wire.chapters.map(toChapter),
});

const DATABASES: { key: string; label: string; url: (kind: MediaKind, id: string) => string | undefined }[] = [
  { key: "imdb", label: "IMDb", url: (_, id) => `https://www.imdb.com/title/${id}/` },
  {
    key: "tmdb",
    label: "TMDB",
    url: (kind, id) =>
      kind === "movie" || kind === "series"
        ? `https://www.themoviedb.org/${kind === "movie" ? "movie" : "tv"}/${id}`
        : undefined,
  },
  {
    key: "tvdb",
    label: "TheTVDB",
    url: (kind, id) =>
      kind === "movie" || kind === "series" ? `https://thetvdb.com/dereferrer/${kind}/${id}` : undefined,
  },
];

/** Links for the databases an item has an id in. Servers differ in how they write the names. */
export function databaseLinks(kind: MediaKind, ids: Record<string, string>): ItemDetail["links"] {
  const known = new Map(Object.entries(ids).map(([key, id]) => [key.toLowerCase(), id]));
  return DATABASES.flatMap(({ key, label, url }) => {
    const id = known.get(key);
    const link = id ? url(kind, encodeURIComponent(id)) : undefined;
    return link ? [{ label, url: link }] : [];
  });
}

const avatarUrl = (server: string, userId: string, tag: Maybe<string>) =>
  tag
    ? `${server.replace(/\/+$/, "")}/Users/${encodeURIComponent(userId)}/Images/Primary?tag=${encodeURIComponent(tag)}&maxWidth=${AVATAR_WIDTH * 2}`
    : undefined;

export const toPublicUser = (wire: WirePublicUser, server: string): PublicUser => ({
  id: wire.id,
  name: wire.name,
  avatarUrl: avatarUrl(server, wire.id, wire.primary_image_tag),
  hasPassword: wire.has_password,
});

export const toAccount = (wire: WireAccount): SavedAccount => ({
  id: `${wire.server.id}:${wire.user_id}`,
  serverId: wire.server.id,
  userId: wire.user_id,
  name: wire.username,
  serverUrl: wire.server.base_url,
  avatarUrl: avatarUrl(wire.server.base_url, wire.user_id, wire.avatar_tag),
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

const SORTS: Record<Sort, [by: string, order: "ascending" | "descending"]> = {
  added: ["date_created", "descending"],
  title: ["name", "ascending"],
  year: ["premiere_date", "descending"],
  rating: ["community_rating", "descending"],
};

const HOME_ROW_LIMIT = 20;
const SIMILAR_LIMIT = 20;
const PERSON_LIMIT = 100;

/** `resolvePlaybackJson`'s stand-ins for an index. */
const SERVER_DEFAULT = -1;
const NO_SUBTITLES = -2;

/** Builds a deterministic Jellyfin image URL without an FFI round-trip per item. */
const imageUrl = (base: string, id: string, kind: "Primary" | "Backdrop/0", tag: string, maxWidth: number) => {
  if (!base) return "";
  let url = `${base}/Items/${encodeURIComponent(id)}/Images/${kind}`;
  let hasQuery = false;
  if (tag) {
    url += `?tag=${encodeURIComponent(tag)}`;
    hasQuery = true;
  }
  if (maxWidth > 0) {
    url += `${hasQuery ? "&" : "?"}maxWidth=${maxWidth}`;
  }
  return url;
};

/** The server's data through `session`, which must be signed in. */
export function liveSource(session: FinshSession): Source {
  const baseUrl = session.serverUrl.replace(/\/+$/, "");
  const images: ImageUrls = {
    primary: (id, tag, width) => imageUrl(baseUrl, id, "Primary", tag, width),
    backdrop: (id, tag, width) => imageUrl(baseUrl, id, "Backdrop/0", tag, width),
  };
  const item = (wire: WireItem) => toItem(wire, images);

  const toHub = (hub: WireHub): HomeHub => ({
    libraries: hub.libraries,
    continueWatching: hub.continue_watching.map(item),
    nextUp: hub.next_up.map(item),
    latest: hub.latest_by_library.map(({ library, items }) => ({ library, items: items.map(item) })),
  });

  const toWireQuery = ({
    parentId,
    search,
    kinds = [],
    genre,
    watched = "all",
    favorites,
    sort,
    start,
    limit,
  }: ItemQuery) => {
    const [by, order] = SORTS[sort];
    return {
      parent_id: parentId || null,
      search_term: search || null,
      include_item_types: kinds,
      genres: genre ? [genre] : [],
      is_played: watched === "all" ? null : watched === "watched",
      is_favorite: favorites ? true : null,
      sort_by: by,
      sort_order: order,
      start_index: start,
      limit,
    };
  };

  return {
    async home(): Promise<HomeHub> {
      return toHub(await call<WireHub>(session.loadHomeHubJson(HOME_ROW_LIMIT)));
    },
    async cachedHome(): Promise<HomeHub | null> {
      const result = await callResult<WireHub | null>(session.loadCachedHomeHubJson());
      return result.ok && result.value ? toHub(result.value) : null;
    },
    async items(q) {
      const page = await call<{ items: WireItem[]; total_count: number }>(
        session.queryItemsQueryJson(JSON.stringify(toWireQuery(q))),
      );
      return { items: page.items.map(item), total: page.total_count };
    },
    async cachedItems(q) {
      if (q.start !== 0 || q.search?.trim()) return null;
      const result = await callResult<{ items: WireItem[]; total_count: number } | null>(
        session.loadCachedItemsQueryJson(JSON.stringify(toWireQuery(q))),
      );
      return result.ok && result.value ? { items: result.value.items.map(item), total: result.value.total_count } : null;
    },
    detail: async (id) => toDetail(await call<WireDetail>(session.getItemDetailJson(id)), images),
    cachedDetail: async (id) => {
      const result = await callResult<WireDetail | null>(session.loadCachedItemDetailJson(id));
      return result.ok && result.value ? toDetail(result.value, images) : null;
    },
    seasons: async (id) => (await call<WireItem[]>(session.getSeasonsJson(id))).map(item),
    cachedSeasons: async (id) => {
      const result = await callResult<WireItem[] | null>(session.loadCachedSeasonsJson(id));
      return result.ok && result.value ? result.value.map(item) : null;
    },
    episodes: async (id, seasonId) => (await call<WireItem[]>(session.getEpisodesJson(id, seasonId))).map(item),
    cachedEpisodes: async (id, seasonId) => {
      const result = await callResult<WireItem[] | null>(session.loadCachedEpisodesJson(id, seasonId));
      return result.ok && result.value ? result.value.map(item) : null;
    },
    cachedSearch: async (query, limit = 20) =>
      (await call<WireItem[]>(session.searchCachedItemsJson(query, limit))).map(item),
    cacheStats: async () => {
      const stats = await call<{
        item_count: number;
        detail_count: number;
        image_count: number;
        image_bytes: number;
      }>(session.cacheStatsJson());
      return {
        itemCount: stats.item_count,
        detailCount: stats.detail_count,
        imageCount: stats.image_count,
        imageBytes: stats.image_bytes,
      };
    },
    clearCache: async () => {
      await call(session.clearCacheJson());
    },
    async setPlayed(id, played) {
      await call(session.setPlayedJson(id, played ? "played" : "unplayed"));
    },
    async setFavorite(id, favorite) {
      await call(session.setFavoriteJson(id, favorite ? "favorite" : "unfavorite"));
    },
    async createPlaylist(name, itemIds) {
      return call<string>(session.createPlaylistJson(name, itemIds.join(",")));
    },
    async addToPlaylist(playlistId, itemIds) {
      await call(session.addToPlaylistJson(playlistId, itemIds.join(",")));
    },
    similar: async (id) => (await call<WireItem[]>(session.getSimilarItemsJson(id, SIMILAR_LIMIT))).map(item),
    personItems: async (id) => (await call<WireItem[]>(session.getPersonItemsJson(id, PERSON_LIMIT))).map(item),
    segments: async (id) =>
      (
        await call<{ kind: SegmentKind; start_ms: number; end_ms: number }[]>(session.getMediaSegmentsJson(id))
      ).map(({ kind, start_ms, end_ms }) => ({ kind, startMs: start_ms, endMs: end_ms })),
    plan: async (id, startMs, audioIndex = SERVER_DEFAULT, burnIn, maxBitrateBps) =>
      toPlan(
        await call<WirePlan>(
          session.resolvePlaybackWithBitrateJson(
            id,
            useExternalMpv() ? "mpv" : platform.os,
            startMs,
            audioIndex,
            burnIn ?? NO_SUBTITLES,
            maxBitrateBps ?? 0,
          ),
        ),
      ),
    async report(event, report) {
      await call(session.reportPlaybackJson(event, reportJson(report)));
    },
    previewSheet: (id, { mediaSourceId, width }, sheet) =>
      session.trickplayTileForSourceUrl(id, mediaSourceId, width, sheet),
    async subtitles(plan, index, signal) {
      const response = await fetch(session.subtitleUrl(plan.itemId, plan.mediaSourceId, index, "vtt"), { signal });
      if (!response.ok) throw new Error(`Subtitles answered ${response.status}`);
      return response.text();
    },
    audioUrl: (itemId) => session.audioStreamUrl(itemId),
  };
}
