import { batch, signal } from "nsh";
import { createNavStack } from "nsh/base";
import { FinshSession } from "finsh-native";
import type { MediaItem } from "./types";

export type Section = "home" | "movies" | "shows" | "music" | "search" | "settings";
export type Route = { name: "section"; section: Section } | { name: "item"; id: string };

const session = new FinshSession();

// `FinshSession` isn't reactive, so the UI keeps the mode it last read from it.
const readMode = () => (session.isSignedIn ? ("signedIn" as const) : ("signedOut" as const));
const modeSignal = signal<"signedOut" | "signedIn" | "demo">(readMode());

export const mode = () => modeSignal();
export const serverUrl = () => session.serverUrl;
export const username = () => session.username;

export const nav = createNavStack<Route>([{ name: "section", section: "home" }]);

/** The section the navigation highlights: the bottom of the stack. */
export const currentSection = (): Section => {
  const root = nav.routes()[0];
  return root?.name === "section" ? root.section : "home";
};

export function openSection(section: Section) {
  if (section === currentSection()) nav.popToRoot();
  else nav.setRoutes([{ name: "section", section }]);
}

export const openItem = (item: MediaItem) => nav.push({ name: "item", id: item.id });

export function startDemo() {
  batch(() => {
    nav.setRoutes([{ name: "section", section: "home" }]);
    modeSignal.set("demo");
  });
}

/** Back to the Connect screen. Ends the demo; a real session needs a sign-out in the bridge first. */
export const leaveDemo = () => modeSignal.set(readMode());

export type AuthResult = { ok: true } | { ok: false; message: string };

const UNAVAILABLE = "Signing in isn't available in this build yet. Use Demo Preview to look around.";

const connect = (url: string): AuthResult =>
  session.setServerUrl(url) ? { ok: true } : { ok: false, message: "Enter a full server address." };

// The two seams for real authentication. Once the bridge can sign in, call it
// here and finish with `modeSignal.set(readMode())`.

export async function signInWithPassword(url: string, _username: string, _password: string): Promise<AuthResult> {
  const connected = connect(url);
  return connected.ok ? { ok: false, message: UNAVAILABLE } : connected;
}

export async function startQuickConnect(url: string): Promise<AuthResult> {
  const connected = connect(url);
  return connected.ok ? { ok: false, message: UNAVAILABLE } : connected;
}
