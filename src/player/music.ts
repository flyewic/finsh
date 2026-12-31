import { batch, computed, signal } from "nsh";
import { source } from "../store";
import type { MediaItem } from "../types";
import { clearSystemMedia, updateSystemMedia } from "./mediaSession";

const queueSignal = signal<MediaItem[]>([]);
const indexSignal = signal(0);
const pausedSignal = signal(false);
const positionMsSignal = signal(0);
const durationMsSignal = signal(0);
const streamUrlSignal = signal("");
const errorSignal = signal("");
const playKeySignal = signal(0);

export const currentTrack = computed<MediaItem | null>(() => queueSignal()[indexSignal()] ?? null);
export const musicPaused = () => pausedSignal();
export const musicPositionMs = () => positionMsSignal();
export const musicDurationMs = () => durationMsSignal();
export const musicStreamUrl = () => streamUrlSignal();
export const musicError = () => errorSignal();
export const musicPlayKey = () => playKeySignal();
export const hasPrevTrack = computed(() => indexSignal() > 0);
export const hasNextTrack = computed(() => indexSignal() + 1 < queueSignal().length);

const MUSIC_MEDIA_OWNER = Symbol("finsh.music");

function syncMusicMediaSession() {
  const track = currentTrack();
  if (!track) {
    clearSystemMedia(MUSIC_MEDIA_OWNER);
    return;
  }
  updateSystemMedia(
    MUSIC_MEDIA_OWNER,
    {
      title: track.title,
      artist: track.subtitle ?? null,
    },
    pausedSignal() ? "paused" : "playing",
    {
      play: () => {
        if (!currentTrack()) return;
        if (errorSignal()) {
          loadAt(indexSignal());
          return;
        }
        pausedSignal.set(false);
        syncMusicMediaSession();
      },
      pause: () => pauseMusic(),
      stop: () => stopMusic(),
    },
  );
}

/** Re-publishes music metadata to OS media controls if a music track is still loaded. */
export function restoreMusicMediaSession() {
  if (currentTrack()) syncMusicMediaSession();
}

function loadAt(idx: number) {
  const track = queueSignal()[idx];
  if (!track) {
    stopMusic();
    return;
  }
  const url = source().audioUrl(track.id);
  batch(() => {
    indexSignal.set(idx);
    pausedSignal.set(false);
    positionMsSignal.set(0);
    durationMsSignal.set(track.runtimeMs);
    errorSignal.set("");
    streamUrlSignal.set(url);
    playKeySignal.update((k) => k + 1);
  });
  syncMusicMediaSession();
}

/** Starts playing `tracks` from `startIndex` in the persistent mini-player. */
export function playTracks(tracks: MediaItem[], startIndex = 0) {
  if (!tracks.length) return;
  const clamped = Math.max(0, Math.min(tracks.length - 1, startIndex));
  batch(() => {
    queueSignal.set(tracks);
    loadAt(clamped);
  });
}

export function toggleMusicPaused() {
  if (!currentTrack()) return;
  if (errorSignal()) {
    loadAt(indexSignal());
    return;
  }
  pausedSignal.set(!pausedSignal());
  syncMusicMediaSession();
}

export function pauseMusic() {
  if (currentTrack()) {
    pausedSignal.set(true);
    syncMusicMediaSession();
  }
}

export function nextTrack() {
  if (indexSignal() + 1 < queueSignal().length) loadAt(indexSignal() + 1);
  else stopMusic();
}

export function prevTrack() {
  if (indexSignal() > 0) loadAt(indexSignal() - 1);
}

export function stopMusic() {
  batch(() => {
    queueSignal.set([]);
    indexSignal.set(0);
    pausedSignal.set(false);
    positionMsSignal.set(0);
    durationMsSignal.set(0);
    streamUrlSignal.set("");
    errorSignal.set("");
  });
  clearSystemMedia(MUSIC_MEDIA_OWNER);
}

export function onMusicLoad(durationSeconds: number) {
  if (durationSeconds > 0 && Number.isFinite(durationSeconds)) {
    durationMsSignal.set(durationSeconds * 1000);
  }
}

export function onMusicProgress(seconds: number) {
  if (Number.isFinite(seconds) && seconds >= 0) {
    positionMsSignal.set(seconds * 1000);
  }
}

export function onMusicError(message: string) {
  batch(() => {
    errorSignal.set(message || "Couldn't play this track.");
    pausedSignal.set(true);
  });
  syncMusicMediaSession();
}
