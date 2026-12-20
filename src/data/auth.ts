import type { FinshSession } from "finsh-native";
import type { SavedAccount } from "../types";
import { BridgeError, call, type QuickConnectState } from "./bridge";

const POLL_MS = 2000;
/** Jellyfin drops an unused code after ten minutes. */
const CODE_LIFETIME_MS = 10 * 60_000;
/** Polls that may fail in a row, so a dropped packet doesn't cost the user their code. */
const POLL_RETRIES = 3;

/** The user's own cancellation. Nothing to report. */
export class Cancelled extends Error {}

export const pause = (ms: number, signal: AbortSignal) =>
  new Promise<void>((resolve) => {
    if (signal.aborted) return resolve();
    const onAbort = () => {
      clearTimeout(timer);
      resolve();
    };
    const timer = setTimeout(() => {
      signal.removeEventListener("abort", onAbort);
      resolve();
    }, ms);
    signal.addEventListener("abort", onAbort, { once: true });
  });

/**
 * A sign-in that ended after the user walked away must not leave a session behind,
 * or take the place of the account that was open.
 */
async function settle(session: FinshSession, signal: AbortSignal, previous?: SavedAccount) {
  if (!signal.aborted) return;
  await session.signOut();
  if (previous) await call(session.switchAccountJson(previous.serverId, previous.userId));
  throw new Cancelled();
}

export async function passwordSignIn(
  session: FinshSession,
  url: string,
  username: string,
  password: string,
  signal: AbortSignal,
  previous?: SavedAccount,
) {
  await call(session.probeServerJson(url));
  if (signal.aborted) throw new Cancelled();
  try {
    await call(session.signInJson(url, username, password));
  } catch (error) {
    if (error instanceof BridgeError && error.detail === "authentication failed") {
      throw new BridgeError("That username and password don't match an account on this server.", error.detail);
    }
    throw error;
  }
  await settle(session, signal, previous);
}

/** Shows a code through `onCode`, then waits until the user approves it on another device. */
export async function quickConnect(
  session: FinshSession,
  url: string,
  onCode: (code: string) => void,
  signal: AbortSignal,
  previous?: SavedAccount,
) {
  const expired = () => new BridgeError("That code expired. Get a new one to try again.", "quick connect expired");
  await call(session.probeServerJson(url));
  if (signal.aborted) throw new Cancelled();

  let challenge: QuickConnectState;
  try {
    challenge = await call<QuickConnectState>(session.initiateQuickConnectJson(url));
  } catch (error) {
    if (error instanceof BridgeError && !error.detail.startsWith("network error")) {
      throw new BridgeError("Quick Connect is turned off on this server. Sign in with a password instead.", error.detail);
    }
    throw error;
  }
  if (signal.aborted) throw new Cancelled();
  onCode(challenge.code);

  const deadline = Date.now() + CODE_LIFETIME_MS;
  let failures = 0;
  while (!challenge.authenticated) {
    await pause(POLL_MS, signal);
    if (signal.aborted) throw new Cancelled();
    if (Date.now() > deadline) throw expired();
    try {
      challenge = await call<QuickConnectState>(session.pollQuickConnectJson(url, challenge.secret));
      failures = 0;
    } catch (error) {
      if (error instanceof BridgeError && error.detail.startsWith("protocol error: HTTP 404")) throw expired();
      if (++failures > POLL_RETRIES) throw error;
    }
    if (signal.aborted) throw new Cancelled();
  }
  await call(session.completeQuickConnectJson(url, challenge.secret));
  await settle(session, signal, previous);
}
