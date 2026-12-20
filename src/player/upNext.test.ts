import { describe, expect, test } from "nsh/test";
import type { MediaItem } from "../types";
import { findAdjacentEpisodes } from "./upNext";

const ep = (id: string, seasonNumber: number, episodeNumber: number): MediaItem => ({
  id,
  title: `Episode ${episodeNumber}`,
  subtitle: "Severance",
  kind: "episode",
  seasonNumber,
  episodeNumber,
  seriesId: "ser-severance",
  runtimeMs: 2_700_000,
  resumeMs: 0,
  played: false,
  isFavorite: false,
  art: { base: "#111", glow: "#222", x: 0.5, y: 0.5 },
});

describe("findAdjacentEpisodes", () => {
  test("finds previous and next across seasons", () => {
    const list = [ep("s1e1", 1, 1), ep("s1e2", 1, 2), ep("s2e1", 2, 1)];
    expect(findAdjacentEpisodes(list, "s1e1")).toEqual({ prev: null, next: list[1] });
    expect(findAdjacentEpisodes(list, "s1e2")).toEqual({ prev: list[0], next: list[2] });
    expect(findAdjacentEpisodes(list, "s2e1")).toEqual({ prev: list[1], next: null });
    expect(findAdjacentEpisodes(list, "missing")).toEqual({ prev: null, next: null });
  });
});
