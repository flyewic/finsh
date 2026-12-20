import { describe, expect, test } from "nsh/test";
import { startDemo } from "../store";
import type { MediaItem } from "../types";
import {
  currentTrack,
  hasNextTrack,
  hasPrevTrack,
  musicPaused,
  musicStreamUrl,
  nextTrack,
  playTracks,
  prevTrack,
  stopMusic,
  toggleMusicPaused,
} from "./music";

const track = (id: string, title: string): MediaItem => ({
  id,
  kind: "audio",
  title,
  subtitle: "Daft Punk",
  runtimeMs: 240_000,
  resumeMs: 0,
  played: false,
  isFavorite: false,
  art: { base: "#111", glow: "#222", x: 0.5, y: 0.5 },
});

describe("music queue", () => {
  test("plays, pauses, advances, rewinds and stops cleanly", async () => {
    await startDemo();
    const list = [track("t1", "One More Time"), track("t2", "Aerodynamic")];
    playTracks(list, 0);
    expect(currentTrack()?.id).toBe("t1");
    expect(musicStreamUrl().length > 0).toBe(true);
    expect(hasPrevTrack()).toBe(false);
    expect(hasNextTrack()).toBe(true);

    toggleMusicPaused();
    expect(musicPaused()).toBe(true);

    nextTrack();
    expect(currentTrack()?.id).toBe("t2");
    expect(musicPaused()).toBe(false);
    expect(hasPrevTrack()).toBe(true);
    expect(hasNextTrack()).toBe(false);

    prevTrack();
    expect(currentTrack()?.id).toBe("t1");

    stopMusic();
    expect(currentTrack()).toBeNull();
  });
});
