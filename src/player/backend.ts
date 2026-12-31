import { platform } from "nsh";
import { FinshMeta, type FinshSession } from "finsh-native";
import { call, decode, decodeResult } from "../data/bridge";
import { persistedSignal } from "../data/persisted";

export type PlayerBackendChoice = "system" | "embedded_mpv" | "external_mpv";

export interface ExternalMpvStatus {
  active: boolean;
  positionMs: number;
  durationMs: number;
  isPaused: boolean;
  ended: boolean;
  error?: string;
}

const BACKEND_KEY = "finsh.playerBackend";

/** Whether the host machine can embed `libmpv` directly in a native GL surface. */
export const embeddedMpvAvailable = (): boolean =>
  platform.os === "linux" && FinshMeta.embeddedMpvAvailable();

/** Whether the host machine has the `mpv` CLI available on `PATH`. */
export const externalMpvAvailable = (): boolean => platform.desktop && FinshMeta.externalMpvAvailable();

const defaultBackend = (): PlayerBackendChoice => (embeddedMpvAvailable() ? "embedded_mpv" : "system");

const choice = persistedSignal<PlayerBackendChoice>(BACKEND_KEY, defaultBackend(), (saved) => {
  if (saved === "system") return "system";
  if (saved === "auto") return defaultBackend();
  if (saved === "embedded_mpv") return "embedded_mpv";
  if (saved === "external_mpv" || saved === "mpv") return "external_mpv";
  return undefined;
});
void choice.load();

export const playerBackendChoice = (): PlayerBackendChoice => {
  const saved = choice();
  if (saved === "embedded_mpv" && !embeddedMpvAvailable()) return "system";
  if (saved === "external_mpv" && !externalMpvAvailable()) return defaultBackend();
  return saved;
};

export const setPlayerBackendChoice = (next: PlayerBackendChoice) => choice.set(next);

/** Whether playback should render through the in-process `libmpv` GL surface. */
export const useEmbeddedMpv = (): boolean => embeddedMpvAvailable() && playerBackendChoice() === "embedded_mpv";

/** Whether playback should launch out-of-process `mpv` with JSON-IPC tracking. */
export const useExternalMpv = (): boolean => externalMpvAvailable() && playerBackendChoice() === "external_mpv";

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
  // Best-effort cleanup on unmount.
  void decodeResult(session.stopExternalMpvJson());
}
