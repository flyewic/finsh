import { describe, expect, test } from "nsh/test";
import type { Source } from "../data/source";
import type { ItemDetail, MediaItem } from "../types";
import { findAdjacentEpisodes, loadAdjacentEpisodes } from "./upNext";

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

const seasonItem = (id: string, seasonNumber: number): MediaItem => ({
  id,
  title: `Season ${seasonNumber}`,
  kind: "season",
  seasonNumber,
  seriesId: "ser-severance",
  runtimeMs: 0,
  resumeMs: 0,
  played: false,
  isFavorite: false,
  art: { base: "#111", glow: "#222", x: 0.5, y: 0.5 },
});

const asDetail = (item: MediaItem): ItemDetail => ({
  ...item,
  genres: [],
  studios: [],
  people: [],
  audioTracks: [],
  subtitleTracks: [],
  chapters: [],
  links: [],
  providerIds: {},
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

describe("loadAdjacentEpisodes", () => {
  const s1 = [ep("s1e1", 1, 1), ep("s1e2", 1, 2), ep("s1e3", 1, 3)];
  const s2 = [ep("s2e1", 2, 1), ep("s2e2", 2, 2)];
  const s3 = [ep("s3e1", 3, 1)];

  function mockSource() {
    const episodeCalls: string[] = [];
    let detailCalls = 0;
    let seasonCalls = 0;
    const library = {
      async detail(id: string) {
        detailCalls++;
        const all = [...s1, ...s2, ...s3];
        const found = all.find((item) => item.id === id);
        if (!found) throw new Error("not found");
        return asDetail(found);
      },
      async seasons() {
        seasonCalls++;
        return [seasonItem("s1", 1), seasonItem("s2", 2), seasonItem("s3", 3)];
      },
      async episodes(_seriesId: string, seasonId: string) {
        episodeCalls.push(seasonId);
        if (seasonId === "s1") return s1;
        if (seasonId === "s2") return s2;
        if (seasonId === "s3") return s3;
        return [];
      },
    } as unknown as Source;
    return { library, episodeCalls, counts: () => ({ detailCalls, seasonCalls }) };
  }

  test("skips all network calls for non-episode detail", async () => {
    const { library, episodeCalls, counts } = mockSource();
    const movie = asDetail({ ...ep("m1", 0, 0), kind: "movie", seriesId: undefined });
    expect(await loadAdjacentEpisodes(library, "m1", undefined, movie)).toEqual({ prev: null, next: null });
    expect(counts()).toEqual({ detailCalls: 0, seasonCalls: 0 });
    expect(episodeCalls).toEqual([]);
  });

  test("fetches only the current season for a middle episode", async () => {
    const { library, episodeCalls } = mockSource();
    const adj = await loadAdjacentEpisodes(library, "s1e2", "ser-severance", asDetail(s1[1]!));
    expect(adj).toEqual({ prev: s1[0], next: s1[2] });
    expect(episodeCalls).toEqual(["s1"]);
  });

  test("fetches only the previous season when at the first episode of a season", async () => {
    const { library, episodeCalls } = mockSource();
    const adj = await loadAdjacentEpisodes(library, "s2e1", "ser-severance", asDetail(s2[0]!));
    expect(adj).toEqual({ prev: s1[2], next: s2[1] });
    expect(episodeCalls).toEqual(["s2", "s1"]);
  });

  test("fetches only the next season when at the last episode of a season", async () => {
    const { library, episodeCalls } = mockSource();
    const adj = await loadAdjacentEpisodes(library, "s1e3", "ser-severance", asDetail(s1[2]!));
    expect(adj).toEqual({ prev: s1[1], next: s2[0] });
    expect(episodeCalls).toEqual(["s1", "s2"]);
  });
});
