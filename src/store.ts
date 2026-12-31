import { batch, computed, context, type Resource, signal } from "nsh";
import { createNavStack } from "nsh/base";
import { FinshSession } from "finsh-native";
import { passwordSignIn, quickConnect } from "./data/auth";
import { BridgeError, call, callResult, errorText, liveSource, toAccount, toPublicUser, type WireAccount, type WirePublicUser } from "./data/bridge";
import { persistedSignal } from "./data/persisted";
import type { Source } from "./data/source";
import * as Res from "./std/result";
import { cardSubtitle, cardTitle } from "./format";
import type { HomeHub, MediaItem, SavedAccount, SeerrTitle } from "./types";

export type Route =
  | { name: "home" }
  | { name: "libraries" }
  | { name: "library"; id: string }
  | { name: "favorites" }
  | { name: "collections" }
  | { name: "genre"; genre: string }
  | { name: "person"; id: string; personName: string }
  | { name: "search"; text?: string }
  | { name: "discover"; text?: string }
  | { name: "title"; title: SeerrTitle }
  | { name: "connectSeerr" }
  | { name: "ratingSites" }
  | { name: "admin" }
  | { name: "settings" }
  | { name: "item"; id: string };
/** Pages that open on top of a section. */
const pushed = ["item", "genre", "person", "title", "connectSeerr", "ratingSites"] as const;
export type Pushed = (typeof pushed)[number];
export const isPushed = (route: Route) => (pushed as readonly string[]).includes(route.name);
export type Section = Exclude<Route, { name: Pushed }>;

/** What the player needs before the server has answered anything. */
export interface PlayRequest {
  itemId: string;
  title: string;
  subtitle?: string;
  seriesId?: string;
  startMs: number;
}
export interface ConnectPrefill {
  serverUrl: string;
  username: string;
}
export type RootRoute =
  | { name: "shell" }
  | { name: "player"; request: PlayRequest }
  | { name: "accounts"; notice?: string }
  | { name: "connect"; prefill?: ConnectPrefill };

/** For `integrations.ts`. Screens go through `source()`. */
const hostDirs = process as { dataDir?: string; cacheDir?: string };
export const session = new FinshSession(hostDirs.dataDir ?? "", hostDirs.cacheDir ?? "");

type Account = { mode: "signedOut" } | { mode: "signedIn" | "demo"; source: Source };

// `FinshSession` isn't reactive, so the UI keeps the state it last read from it.
const readAccount = (): Account =>
  session.isSignedIn ? { mode: "signedIn", source: liveSource(session) } : { mode: "signedOut" };
const account = signal<Account>(readAccount());

export const mode = () => account().mode;
export const serverUrl = () => {
  account();
  return session.serverUrl;
};
export const username = () => {
  account();
  return session.username;
};

/** The current library's data. Only the signed-in screens call it. */
export function source(): Source {
  const current = account();
  if (current.mode === "signedOut") throw new Error("No library is open");
  return current.source;
}

// Screens read this in their loads, so watching something refreshes what they show.
const versionSignal = signal(0);
export const dataVersion = () => versionSignal();
export const invalidateData = () => versionSignal.update((n) => n + 1);

/** The Home hub, loaded once by the shell: it also names the libraries. */
export const Hub = context<Resource<HomeHub> | null>(null);

/** The app itself, with the player over it. */
export const rootNav = createNavStack<RootRoute>([{ name: "shell" }]);
export const nav = createNavStack<Route>([{ name: "home" }]);

const isSection = (route: Route | undefined): route is Section =>
  !!route && !isPushed(route);

/** The section the navigation highlights. */
export const currentSection = (): Section => {
  const routes = nav.routes();
  const library = routes.find((route) => route.name === "library" || route.name === "favorites");
  const root = library ?? routes[0];
  return isSection(root) ? root : { name: "home" };
};

export const sameSection = (a: Section, b: Section): boolean =>
  a.name === b.name && (a.name !== "library" || a.id === (b as { id: string }).id);

export function openSection(section: Section) {
  const root = nav.routes()[0];
  if (isSection(root) && sameSection(root, section)) nav.popToRoot();
  else nav.setRoutes([section]);
}

/** The Search page, which has room for every result. */
export const openSearch = (text?: string) => nav.setRoutes([{ name: "search", text }]);
/** What Seerr knows, which the library may not have. */
export const openDiscover = (text?: string) => nav.setRoutes([{ name: "discover", text }]);
export const openTitle = (title: SeerrTitle) => nav.push({ name: "title", title });
export const openItem = (item: { id: string }) => nav.push({ name: "item", id: item.id });
export const openGenre = (genre: string) => nav.push({ name: "genre", genre });
export const openPerson = (person: { id: string; name: string }) =>
  nav.push({ name: "person", id: person.id, personName: person.name });
export const openFavorites = () => nav.push({ name: "favorites" });
export const openLibrary = (id: string) => nav.push({ name: "library", id });

function playRequest(item: MediaItem, startMs: number): PlayRequest {
  return {
    itemId: item.id,
    title: cardTitle(item),
    subtitle: item.kind === "episode" ? cardSubtitle(item) : undefined,
    seriesId: item.kind === "episode" ? item.seriesId : undefined,
    startMs,
  };
}

/** Opens the player, where `item` was left off unless `startMs` says otherwise. */
export const play = (item: MediaItem, startMs = item.resumeMs) =>
  rootNav.push({ name: "player", request: playRequest(item, startMs) });

/** Replaces the open player with another episode without stacking player routes. */
export const playReplace = (item: MediaItem, startMs = 0) => {
  const routes = rootNav.routes();
  const base = routes.length > 1 && routes.at(-1)?.name === "player" ? routes.slice(0, -1) : routes;
  rootNav.setRoutes([...base, { name: "player", request: playRequest(item, startMs) }]);
};

function enter(next: Account) {
  batch(() => {
    rootNav.setRoutes([{ name: "shell" }]);
    nav.setRoutes([{ name: "home" }]);
    account.set(next);
  });
  void loadAccounts();
}

const savedAccounts = signal<SavedAccount[]>([]);
const activeId = signal<string | null>(null);
const RECENT_KEY = "recent-accounts";
/** Account ids, the last used first. */
const recent = persistedSignal<string[]>(
  RECENT_KEY,
  [],
  (raw) =>
    Res.match(
      Res.tryCatch(
        (): unknown => JSON.parse(raw),
        () => undefined,
      ),
      {
        ok: (ids) => (Array.isArray(ids) ? ids.filter((id): id is string => typeof id === "string") : undefined),
        err: () => undefined,
      },
    ),
  (ids) => JSON.stringify(ids),
);

/** Every saved sign-in, across servers, the last used first. */
export const accounts = computed(() => {
  const order = new Map(recent().map((id, index) => [id, index]));
  const fallback = order.size;
  const rank = (saved: SavedAccount) => order.get(saved.id) ?? fallback;
  return [...savedAccounts()].sort((a, b) => rank(a) - rank(b));
});
/** The accounts to swap to, the one before this first. */
export const otherAccounts = computed(() => accounts().filter((saved) => !isActive(saved)));

function remember(id: string) {
  if (recent()[0] === id) return;
  recent.set([id, ...recent().filter((other) => other !== id)]);
}
export const isActive = (saved: SavedAccount) => mode() === "signedIn" && saved.id === activeId();

let accountsRun = 0;
/** Reads the saved sign-ins. Without them there's still the sign-in form, so a failure stays quiet. */
export async function loadAccounts() {
  const run = ++accountsRun;
  await recent.load();
  const result = await callResult<WireAccount[]>(session.listAccountsJson());
  if (!result.ok || run !== accountsRun) return;
  const list = result.value.map(toAccount);
  batch(() => {
    savedAccounts.set(list);
    // The session only tells its name and address.
    const same = list.filter((saved) => saved.serverUrl === session.serverUrl && saved.name === session.username);
    if (!same.some((saved) => saved.id === activeId())) activeId.set(same[0]?.id ?? null);
    const id = activeId();
    if (id && mode() === "signedIn") remember(id);
  });
}

export const openAccounts = (notice?: string) => rootNav.push({ name: "accounts", notice });
/** The sign-in form, over whatever is open. */
export const openConnect = (prefill?: ConnectPrefill) => rootNav.push({ name: "connect", prefill });

export async function switchAccount(saved: SavedAccount) {
  await call(session.switchAccountJson(saved.serverId, saved.userId));
  activeId.set(saved.id);
  enter(readAccount());
}

/** The saved sign-in no longer works: what the form needs to renew it. */
export const expired = (error: unknown) => error instanceof BridgeError && error.code === "unauthorized";
export const prefillFor = (saved: SavedAccount): ConnectPrefill => ({
  serverUrl: saved.serverUrl,
  username: saved.name,
});

/** Switches from anywhere in the app, and goes where a failure can be dealt with. */
export async function swapTo(saved: SavedAccount) {
  const switched = await callResult(session.switchAccountJson(saved.serverId, saved.userId));
  if (switched.ok) {
    activeId.set(saved.id);
    enter(readAccount());
    return;
  }
  if (expired(switched.error)) openConnect(prefillFor(saved));
  else openAccounts(errorText(switched.error));
}

/** Back to the account used before this one. */
export function swapBack() {
  const last = otherAccounts()[0];
  if (last) void swapTo(last);
  else openAccounts();
}

export async function removeAccount(saved: SavedAccount) {
  const active = isActive(saved);
  await call(session.removeAccountJson(saved.serverId, saved.userId));
  if (active) enter(readAccount());
  else await loadAccounts();
}

/** Who the server lets its sign-in page show. Servers can hide everyone. */
export const publicUsers = async (url: string) =>
  (await call<WirePublicUser[]>(session.getPublicUsersJson(url))).map((user) => toPublicUser(user, url));

/** The signed-in account, to come back to when adding another is cancelled. */
const current = () => (mode() === "signedIn" ? savedAccounts().find(isActive) : undefined);

export async function startDemo() {
  const { demoSource } = await import("./data/demo");
  enter({ mode: "demo", source: demoSource() });
}
export const leaveDemo = () => enter({ mode: "signedOut" });

export async function signInWithPassword(url: string, user: string, password: string, abort: AbortSignal) {
  await passwordSignIn(session, url, user, password, abort, current());
  enter(readAccount());
}

export async function signInWithQuickConnect(url: string, onCode: (code: string) => void, abort: AbortSignal) {
  await quickConnect(session, url, onCode, abort, current());
  enter(readAccount());
}

/** Signs out of the open account and forgets it. The other saved ones stay. */
export async function signOut() {
  await call(session.signOut());
  activeId.set(null);
  enter(readAccount());
}
