// Seerr: finds and requests what the library doesn't have yet. Its sign-in belongs to the open account.
import type { FinshSession } from "finsh-native";
import { isSafeHttpUrl } from "../format";
import type { Maybe, Ratings, SeerrKind, SeerrSeason, SeerrStatus, SeerrTitle } from "../types";
import { artFor, BridgeError, call } from "./bridge";
import { pollUntil } from "./poll";

const POLL_MS = 2000;
/** Plex drops an unused code after about this long. */
const PIN_LIFETIME_MS = 15 * 60_000;
const POLL_RETRIES = 3;

interface WireTitle {
  tmdb_id: number;
  media_type: SeerrKind;
  title: Maybe<string>;
  year?: Maybe<number>;
  overview?: Maybe<string>;
  poster_url: Maybe<string>;
  rating?: Maybe<number>;
  status: SeerrStatus;
}

interface WirePin {
  id: number;
  auth_url: string;
  auth_token: Maybe<string>;
}

export const toTitle = (wire: WireTitle): SeerrTitle => ({
  id: `${wire.media_type}:${wire.tmdb_id}`,
  tmdbId: wire.tmdb_id,
  kind: wire.media_type,
  title: wire.title ?? "Untitled",
  year: wire.year ?? undefined,
  overview: wire.overview ?? undefined,
  posterUrl: wire.poster_url ?? undefined,
  rating: wire.rating || undefined,
  status: wire.status,
  art: artFor(`${wire.media_type}:${wire.tmdb_id}`),
});

/** Seerr can list a title twice, across pages or for two requests. */
export const unique = (titles: SeerrTitle[]) => [...new Map(titles.map((title) => [title.id, title])).values()];

const titles = async (request: Promise<string>) => unique((await call<WireTitle[]>(request)).map(toTitle));

export type Feed = "trending" | "movies" | "tv";
export interface SeerrAccount {
  url: string;
  name?: string;
}
export type SeerrLogin =
  | { method: "jellyfin" | "local"; user: string; password: string }
  | { method: "key"; key: string };

export async function seerrAccount(session: FinshSession): Promise<SeerrAccount | null> {
  const status = await call<{ configured: boolean; base_url: Maybe<string>; display_name: Maybe<string> }>(
    session.seerrStatusJson(),
  );
  return status.configured ? { url: status.base_url ?? "", name: status.display_name ?? undefined } : null;
}

export async function seerrSignIn(session: FinshSession, url: string, login: SeerrLogin) {
  if (login.method === "key") {
    await call(session.configureSeerrJson(url, login.key));
    // A key is stored as it is. Only using it tells whether it works.
    try {
      await call(session.seerrDiscoverJson("trending", 1));
    } catch (error) {
      try {
        await call(session.seerrSignOutJson());
      } catch {
        // Don't mask the original error.
      }
      throw error;
    }
    return;
  }
  const signIn = login.method === "jellyfin" ? session.seerrAuthJellyfinJson : session.seerrAuthLocalJson;
  try {
    await call(signIn.call(session, url, login.user, login.password));
  } catch (error) {
    if (error instanceof BridgeError && error.detail === "seerr authentication failed") {
      throw new BridgeError("Seerr didn't accept that name and password.", error.detail);
    }
    throw error;
  }
}

/** Opens Plex's own page through `onUrl` and waits until the user approves there. */
export async function seerrPlexSignIn(
  session: FinshSession,
  url: string,
  onUrl: (url: string) => void,
  signal: AbortSignal,
) {
  let pin = await call<WirePin>(session.seerrInitiatePlexPinJson());
  if (signal.aborted) return;
  if (!isSafeHttpUrl(pin.auth_url, { httpsOnly: true })) {
    throw new BridgeError("Plex sent an invalid sign-in address.", "invalid plex auth url");
  }
  onUrl(pin.auth_url);
  if (!pin.auth_token) {
    const resolved = await pollUntil({
      intervalMs: POLL_MS,
      lifetimeMs: PIN_LIFETIME_MS,
      maxRetries: POLL_RETRIES,
      signal,
      poll: () => call<WirePin>(session.seerrPollPlexPinJson(pin.id)),
      isDone: (next) => Boolean(next.auth_token),
      onTimeout: () => new BridgeError("Plex didn't hear from you in time. Try again.", "pin expired"),
    });
    if (!resolved || !resolved.auth_token) return;
    pin = resolved;
  }
  if (!pin.auth_token) return;
  await call(session.seerrAuthPlexJson(url, pin.auth_token));
  if (signal.aborted) {
    try {
      await call(session.seerrSignOutJson());
    } catch {
      // Best-effort cleanup on abort.
    }
  }
}

export const seerrApi = (session: FinshSession) => ({
  discover: (feed: Feed, page = 1) => titles(session.seerrDiscoverJson(feed, page)),
  search: (text: string, page = 1) => titles(session.seerrSearchJson(text, page)),
  requests: () => titles(session.seerrRequestsJson(REQUESTS)),
  /** Without the specials, which Seerr leaves out of "all seasons" too. */
  async seasons(tmdbId: number): Promise<SeerrSeason[]> {
    const list = await call<{ season_number: number; name: Maybe<string>; episode_count: Maybe<number> }[]>(
      session.seerrTvSeasonsJson(tmdbId),
    );
    return list
      .filter((season) => season.season_number > 0)
      .map((season) => ({
        number: season.season_number,
        name: season.name || `Season ${season.season_number}`,
        episodes: season.episode_count ?? undefined,
      }));
  },
  /** `seasons` is for shows. */
  async request(title: SeerrTitle, seasons: number[] = []): Promise<SeerrStatus> {
    const made = await call<{ status: SeerrStatus }>(
      session.seerrRequestJson(title.kind, title.tmdbId, seasons.join(",")),
    );
    // Seerr may answer before it has worked out the state.
    return made.status === "unknown" ? "pending" : made.status;
  },
});
const REQUESTS = 20;

interface WireRatings {
  tvdb_score: Maybe<number>;
  imdb_score: Maybe<number>;
  rotten_tomatoes_critics: Maybe<number>;
  rotten_tomatoes_audience: Maybe<number>;
  metacritic: Maybe<number>;
  tmdb_score: Maybe<number>;
  anilist_score: Maybe<number>;
}

/** Only the scores that came back, as their sites write them. */
export function toRatings(wire: WireRatings): Ratings {
  const tenth = (score: number) => score.toFixed(1);
  const share = (score: number) => `${Math.round(score)}%`;
  const all: [string, Maybe<number>, (score: number) => string][] = [
    ["IMDb", wire.imdb_score, tenth],
    ["Rotten Tomatoes", wire.rotten_tomatoes_critics, share],
    ["RT Audience", wire.rotten_tomatoes_audience, share],
    ["Metacritic", wire.metacritic, (score) => String(Math.round(score))],
    ["TMDB", wire.tmdb_score, tenth],
    ["TheTVDB", wire.tvdb_score, tenth],
    ["AniList", wire.anilist_score, share],
  ];
  return all.flatMap(([site, score, write]) => (score ? [{ site, score: write(score) }] : []));
}

export interface RatingKeys {
  tvdb: boolean;
  mdblist: boolean;
}
export const ratingKeys = (session: FinshSession) => call<RatingKeys>(session.ratingsStatusJson());
export const saveRatingKeys = (session: FinshSession, tvdb: string, mdblist: string) =>
  call(session.configureRatingsJson(tvdb, mdblist));
export const externalRatings = async (session: FinshSession, kind: "movie" | "series", ids: Record<string, string>) =>
  toRatings(await call<WireRatings>(session.getExternalRatingsJson(kind, JSON.stringify(ids))));
