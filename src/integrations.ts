// The services next to Jellyfin: Seerr for requests, and rating sites. Both belong to the open account.
import { signal } from "nsh";
import {
  externalRatings,
  type RatingKeys,
  ratingKeys,
  saveRatingKeys,
  type SeerrAccount,
  seerrAccount,
  seerrApi,
  type SeerrLogin,
  seerrPlexSignIn,
  seerrSignIn,
} from "./data/seerr";
import { call } from "./data/bridge";
import { mode, session } from "./store";
import type { ItemDetail, SeerrStatus, SeerrTitle } from "./types";

const NO_KEYS: RatingKeys = { tvdb: false, mdblist: false };
const account = signal<SeerrAccount | null>(null);
const keys = signal<RatingKeys>(NO_KEYS);
/** What was requested here, until the lists load again. */
const requested = signal<Record<string, SeerrStatus>>({});

/** The Seerr sign-in, or `null` without one. */
export const seerrUser = () => account();
export const savedRatingKeys = () => keys();
export const seerr = seerrApi(session);
export const seerrStatusOf = (title: SeerrTitle): SeerrStatus => requested()[title.id] ?? title.status;

let run = 0;
/** Reads what the open account has set up. Without an answer the app works as if it had nothing. */
export async function loadIntegrations() {
  const id = ++run;
  account.set(null);
  keys.set(NO_KEYS);
  requested.set({});
  if (mode() !== "signedIn") return;
  const [user, saved] = await Promise.all([
    seerrAccount(session).catch(() => null),
    ratingKeys(session).catch(() => NO_KEYS),
  ]);
  if (id !== run) return;
  account.set(user);
  keys.set(saved);
}

export async function connectSeerr(url: string, login: SeerrLogin) {
  await seerrSignIn(session, url, login);
  await loadIntegrations();
}

export async function connectSeerrWithPlex(url: string, onUrl: (url: string) => void, abort: AbortSignal) {
  await seerrPlexSignIn(session, url, onUrl, abort);
  if (!abort.aborted) await loadIntegrations();
}

export async function disconnectSeerr() {
  await call(session.seerrSignOutJson());
  await loadIntegrations();
}

export async function requestTitle(title: SeerrTitle, seasons?: number[]) {
  const status = await seerr.request(title, seasons);
  requested.set({ ...requested(), [title.id]: status });
}

export async function setRatingKeys(tvdb: string, mdblist: string) {
  await saveRatingKeys(session, tvdb, mdblist);
  await loadIntegrations();
}

/** Scores from other sites. A detail page is as good as before without them. */
export async function ratingsFor(item: ItemDetail) {
  if (item.kind !== "movie" && item.kind !== "series") return [];
  if (!Object.keys(item.providerIds).length) return [];
  return externalRatings(session, item.kind, item.providerIds).catch(() => []);
}
