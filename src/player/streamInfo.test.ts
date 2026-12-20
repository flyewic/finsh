import { expect, test } from "nsh/test";
import type { PlaybackPlan } from "../types";
import { streamInfo } from "./streamInfo";

const plan = (streamUrl: string, playMethod: PlaybackPlan["playMethod"]): PlaybackPlan => ({
  itemId: "i",
  playSessionId: "p",
  mediaSourceId: "m",
  playMethod,
  streamUrl,
  durationMs: 1,
  audioTracks: [],
  subtitleTracks: [],
  chapters: [],
});

test("a transcode tells what it makes and why, without the token", () => {
  const info = streamInfo(
    plan(
      "https://me:pw@tv.example/videos/1/master.m3u8?api_key=SECRET&VideoCodec=h264&AudioCodec=aac,mp3&VideoBitrate=7800000&AudioBitrate=200000&TranscodeReasons=VideoCodecNotSupported%2CAudioCodecNotSupported",
      "transcode",
    ),
  );
  expect(info).toEqual({
    method: "Transcoding",
    address: "https://tv.example/videos/1/master.m3u8",
    container: "HLS",
    videoCodec: "h264",
    audioCodec: "aac, mp3",
    bitrate: "8.0 Mbps at most",
    reasons: "Video codec not supported, Audio codec not supported",
  });
  expect(JSON.stringify(info).includes("SECRET")).toBe(false);
});

test("a file sent as it is claims nothing about codecs", () => {
  const info = streamInfo(plan("http://a/Videos/1/stream.mkv?Static=true&VideoCodec=hevc", "direct_play"));
  expect(info.method).toBe("Direct play");
  expect(info.container).toBe("MKV");
  expect(info.videoCodec + info.bitrate + info.reasons).toBe("");
});
