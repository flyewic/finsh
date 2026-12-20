import { batch, computed, signal } from "nsh";
import { source } from "../store";
import type { MediaItem } from "../types";

const queueSignal = signal<MediaItem[]>([]);
const indexSignal = signal(0);
const pausedSignal = signal(false);
const positionMsSignal = signal(0);
const durationMsSignal = signal(0);
const streamUrlSignal = signal("");
const errorSignal = signal("");
const playKeySignal = signal(0);

export const musicQueue = () => queueSignal();
export const musicIndex = () => indexSignal();
export const currentTrack = computed<MediaItem | null>(() => queueSignal()[indexSignal()] ?? null);
export const musicPaused = () => pausedSignal();
export const musicPositionMs = () => positionMsSignal();
export const musicDurationMs = () => durationMsSignal();
export const musicStreamUrl = () => streamUrlSignal();
export const musicError = () => errorSignal();
export const musicPlayKey = () => playKeySignal();
export const hasPrevTrack = computed(() => indexSignal() > 0);
export const hasNextTrack = computed(() => indexSignal() + 1 < queueSignal().length);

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
}

export function pauseMusic() {
  if (currentTrack()) pausedSignal.set(true);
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
  errorSignal.set(message || "Couldn't play this track.");
  pausedSignal.set(true);
}
