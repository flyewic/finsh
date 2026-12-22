import { platform } from "nsh";
import { FinshMeta, type FinshSession } from "finsh-native";
import { call, decode } from "../data/bridge";
import { persistedSignal } from "../data/persisted";

export type PlayerBackendChoice = "system" | "external_mpv";

export interface ExternalMpvStatus {
  active: boolean;
  positionMs: number;
  durationMs: number;
  isPaused: boolean;
  ended: boolean;
  error?: string;
}

const BACKEND_KEY = "finsh.playerBackend";

const choice = persistedSignal<PlayerBackendChoice>(BACKEND_KEY, "system", (saved) => {
  if (saved === "system" || saved === "auto") return "system";
  if (saved === "external_mpv" || saved === "mpv") return "external_mpv";
  return undefined;
});
void choice.load();

/** Whether the host machine has the `mpv` CLI available on `PATH`. */
export const externalMpvAvailable = (): boolean => platform.desktop && FinshMeta.externalMpvAvailable();

export const playerBackendChoice = (): PlayerBackendChoice => choice();

export const setPlayerBackendChoice = (next: PlayerBackendChoice) => choice.set(next);

/** Whether playback should launch out-of-process `mpv` with JSON-IPC tracking. */
export const useExternalMpv = (): boolean => externalMpvAvailable() && choice() === "external_mpv";

interface WireExternalMpvStatus {
  active: boolean;
  position_ms: number;
  duration_ms: number;
  is_paused: boolean;
  ended: boolean;
  error?: string | null;
}

const toStatus = (wire: WireExternalMpvStatus): ExternalMpvStatus => ({
  active: wire.active,
  positionMs: wire.position_ms,
  durationMs: wire.duration_ms,
  isPaused: wire.is_paused,
  ended: wire.ended,
  error: wire.error ?? undefined,
});

export async function launchExternalMpv(
  session: FinshSession,
  url: string,
  title: string,
  startSec: number,
): Promise<ExternalMpvStatus> {
  return toStatus(await call<WireExternalMpvStatus>(session.launchExternalMpvJson(url, title, startSec)));
}

export function pollExternalMpvStatus(session: FinshSession): ExternalMpvStatus {
  return toStatus(decode<WireExternalMpvStatus>(session.externalMpvStatusJson()));
}

export function stopExternalMpv(session: FinshSession): void {
  try {
    decode(session.stopExternalMpvJson());
  } catch {
    // Best-effort cleanup on unmount.
  }
}
