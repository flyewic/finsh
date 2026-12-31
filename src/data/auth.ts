import type { FinshSession } from "finsh-native";
import type { SavedAccount } from "../types";
import { BridgeError, call, callResult, type QuickConnectState } from "./bridge";
import { pause, pollUntil } from "./poll";

export { pause };

const POLL_MS = 2000;
/** Jellyfin drops an unused code after ten minutes. */
const CODE_LIFETIME_MS = 10 * 60_000;
/** Polls that may fail in a row, so a dropped packet doesn't cost the user their code. */
const POLL_RETRIES = 3;

/** The user's own cancellation. Nothing to report. */
export class Cancelled extends Error {}

/**
 * A sign-in that ended after the user walked away must not leave a session behind,
 * or take the place of the account that was open.
 */
async function settle(session: FinshSession, signal: AbortSignal, previous?: SavedAccount) {
  if (!signal.aborted) return;
  await call(session.signOut());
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
  const signedIn = await callResult(session.signInJson(url, username, password));
  if (!signedIn.ok) {
    if (signedIn.error.code === "unauthorized") {
      throw new BridgeError(
        "That username and password don't match an account on this server.",
        signedIn.error.detail,
        "unauthorized",
      );
    }
    throw signedIn.error;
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

  const started = await callResult<QuickConnectState>(session.initiateQuickConnectJson(url));
  if (!started.ok) {
    if (started.error.code !== "network") {
      throw new BridgeError(
        "Quick Connect is turned off on this server. Sign in with a password instead.",
        started.error.detail,
        started.error.code,
      );
    }
    throw started.error;
  }
  let challenge = started.value;
  if (signal.aborted) throw new Cancelled();
  onCode(challenge.code);

  if (!challenge.authenticated) {
    const resolved = await pollUntil({
      intervalMs: POLL_MS,
      lifetimeMs: CODE_LIFETIME_MS,
      maxRetries: POLL_RETRIES,
      signal,
      poll: () => call<QuickConnectState>(session.pollQuickConnectJson(url, challenge.secret)),
      isDone: (state) => state.authenticated,
      onTimeout: expired,
      onError: (error) => (error instanceof BridgeError && error.code === "not_found" ? expired() : undefined),
    });
    if (!resolved) throw new Cancelled();
    challenge = resolved;
  }
  await call(session.completeQuickConnectJson(url, challenge.secret));
  await settle(session, signal, previous);
}
