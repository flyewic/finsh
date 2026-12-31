import { expect, test } from "nsh/test";
import type { PlaybackPlan } from "../types";
import { qualityOptionsFor } from "./playback";

const basePlan: PlaybackPlan = {
  itemId: "mov-1",
  playSessionId: "ps-1",
  mediaSourceId: "ms-1",
  playMethod: "direct_play",
  streamUrl: "https://jf.local/Videos/mov-1/stream.mkv?Static=true",
  durationMs: 7_200_000,
  audioTracks: [],
  subtitleTracks: [],
  chapters: [],
};

test("qualityOptionsFor hides 4K presets on a 1080p file and labels Auto with source info", () => {
  const options = qualityOptionsFor({
    ...basePlan,
    sourceWidth: 1920,
    sourceHeight: 800,
    sourceBitrateBps: 28_400_000,
  });
  expect(options[0]?.title).toBe("Auto (1080p · 28 Mbps)");
  const values = new Set(options.map((o) => o.value));
  expect(values.has(120_000_000)).toBe(false);
  expect(values.has(80_000_000)).toBe(false);
  expect(values.has(40_000_000)).toBe(false);
  expect(values.has(20_000_000)).toBe(true);
  expect(values.has(10_000_000)).toBe(true);
});

test("qualityOptionsFor keeps 4K presets below source bitrate on an ultrawide 4K remux", () => {
  const options = qualityOptionsFor({
    ...basePlan,
    sourceWidth: 3840,
    sourceHeight: 1600,
    sourceBitrateBps: 85_000_000,
  });
  expect(options[0]?.title).toBe("Auto (4K · 85 Mbps)");
  const values = new Set(options.map((o) => o.value));
  expect(values.has(120_000_000)).toBe(false);
  expect(values.has(80_000_000)).toBe(true);
  expect(values.has(40_000_000)).toBe(true);
});

test("qualityOptionsFor preserves an already-active quality cap even if above source", () => {
  const options = qualityOptionsFor(
    {
      ...basePlan,
      sourceWidth: 1280,
      sourceHeight: 720,
      sourceBitrateBps: 5_000_000,
    },
    10_000_000,
  );
  expect(options[0]?.title).toBe("Auto (720p · 5.0 Mbps)");
  const values = new Set(options.map((o) => o.value));
  expect(values.has(10_000_000)).toBe(true);
  expect(values.has(6_000_000)).toBe(false);
  expect(values.has(3_000_000)).toBe(true);
});
