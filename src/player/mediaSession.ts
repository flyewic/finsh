import { MediaSession, type MediaMetadata, type MediaSessionPlaybackState } from "nsh";

export interface MediaSessionHandlers {
  play?: () => void;
  pause?: () => void;
  stop?: () => void;
}

let activeOwner: symbol | null = null;

/** Updates OS media controls (MPRIS on Linux, Now Playing on Apple, SMTC on Windows, MediaSession on Android/Web). */
export function updateSystemMedia(
  owner: symbol,
  metadata: MediaMetadata | null,
  state: MediaSessionPlaybackState,
  handlers?: MediaSessionHandlers,
): void {
  activeOwner = owner;
  try {
    MediaSession.metadata = metadata;
    MediaSession.playbackState = state;
    if (handlers) {
      MediaSession.setActionHandler("play", handlers.play ?? null);
      MediaSession.setActionHandler("pause", handlers.pause ?? null);
      MediaSession.setActionHandler("stop", handlers.stop ?? null);
    }
  } catch {
    // Capability unavailable in headless test runner or unsupported host.
  }
}

/** Clears OS media controls only if `owner` still holds the active session. Returns `true` if cleared. */
export function clearSystemMedia(owner: symbol): boolean {
  if (activeOwner !== owner) return false;
  activeOwner = null;
  try {
    MediaSession.setActionHandler("play", null);
    MediaSession.setActionHandler("pause", null);
    MediaSession.setActionHandler("stop", null);
    MediaSession.playbackState = "none";
    MediaSession.metadata = null;
  } catch {
    // Capability unavailable in headless test runner or unsupported host.
  }
  return true;
}
