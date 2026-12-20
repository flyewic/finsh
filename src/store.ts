import { batch, context, type Resource, signal } from "nsh";
import { createNavStack } from "nsh/base";
import { FinshSession } from "finsh-native";
import { passwordSignIn, quickConnect } from "./data/auth";
import { call, liveSource } from "./data/bridge";
import { demoSource } from "./data/demo";
import type { Source } from "./data/source";
import type { HomeHub, MediaItem } from "./types";

export type Route =
  | { name: "home" }
  | { name: "libraries" }
  | { name: "library"; id: string }
  | { name: "genre"; genre: string }
  | { name: "search"; text?: string }
  | { name: "settings" }
  | { name: "item"; id: string };
export type Section = Exclude<Route, { name: "item" | "genre" }>;

/** What the player needs before the server has answered anything. */
export interface PlayRequest {
  itemId: string;
  title: string;
  subtitle?: string;
  startMs: number;
}
export type RootRoute = { name: "shell" } | { name: "player"; request: PlayRequest };

const session = new FinshSession();

type Account = { mode: "signedOut" } | { mode: "signedIn" | "demo"; source: Source };

// `FinshSession` isn't reactive, so the UI keeps the state it last read from it.
const readAccount = (): Account =>
  session.isSignedIn ? { mode: "signedIn", source: liveSource(session) } : { mode: "signedOut" };
const account = signal<Account>(readAccount());

export const mode = () => account().mode;
export const serverUrl = () => session.serverUrl;
export const username = () => session.username;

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
  !!route && route.name !== "item" && route.name !== "genre";

/** The section the navigation highlights. */
export const currentSection = (): Section => {
  const routes = nav.routes();
  const library = routes.find((route) => route.name === "library");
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
export const openItem = (item: { id: string }) => nav.push({ name: "item", id: item.id });
export const openGenre = (genre: string) => nav.push({ name: "genre", genre });
export const openLibrary = (id: string) => nav.push({ name: "library", id });

/** Opens the player, where `item` was left off unless `startMs` says otherwise. */
export const play = (item: MediaItem, startMs = item.resumeMs) =>
  rootNav.push({
    name: "player",
    request: {
      itemId: item.id,
      title: item.kind === "episode" && item.subtitle ? item.subtitle : item.title,
      subtitle: item.kind === "episode" ? `S${item.seasonNumber} E${item.episodeNumber} · ${item.title}` : undefined,
      startMs,
    },
  });

function enter(next: Account) {
  batch(() => {
    rootNav.setRoutes([{ name: "shell" }]);
    nav.setRoutes([{ name: "home" }]);
    account.set(next);
  });
}

export const startDemo = () => enter({ mode: "demo", source: demoSource() });
export const leaveDemo = () => enter({ mode: "signedOut" });

export async function signInWithPassword(url: string, user: string, password: string, abort: AbortSignal) {
  await passwordSignIn(session, url, user, password, abort);
  enter(readAccount());
}

export async function signInWithQuickConnect(url: string, onCode: (code: string) => void, abort: AbortSignal) {
  await quickConnect(session, url, onCode, abort);
  enter(readAccount());
}

export async function signOut() {
  await call(session.signOut());
  enter(readAccount());
}
