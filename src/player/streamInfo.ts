// What the player's info panel says about the stream, read from the plan and its URL.
import * as Res from "../std/result";
import type { PlaybackPlan, PlayMethod } from "../types";

const METHODS: Record<PlayMethod, string> = {
  direct_play: "Direct play",
  direct_stream: "Direct stream",
  transcode: "Transcoding",
};

export interface StreamInfo {
  method: string;
  /** Server and path. Never the query, which holds the access token. */
  address: string;
  container: string;
  /** What the server was asked to make of it. Empty for a file sent as it is. */
  videoCodec: string;
  audioCodec: string;
  bitrate: string;
  /** Why the server converts it. */
  reasons: string;
}

/** `VideoCodecNotSupported` to `Video codec not supported`. */
const words = (name: string) => {
  const text = name.replace(/([a-z])([A-Z])/g, "$1 $2").toLowerCase();
  return text.charAt(0).toUpperCase() + text.slice(1);
};

const unescape = (text: string) =>
  Res.unwrapOr(
    Res.tryCatch(
      () => decodeURIComponent(text.replace(/\+/g, " ")),
      () => text,
    ),
    text,
  );

export function streamInfo(plan: PlaybackPlan): StreamInfo {
  const [address = "", search = ""] = plan.streamUrl.split("#")[0]!.split("?");
  const query = new Map(
    search.split("&").map((pair) => {
      const at = pair.indexOf("=");
      return at < 0 ? [pair.toLowerCase(), ""] : [pair.slice(0, at).toLowerCase(), unescape(pair.slice(at + 1))];
    }),
  );
  const file = address.slice(address.lastIndexOf("/") + 1);
  const extension = file.includes(".") ? file.slice(file.lastIndexOf(".") + 1).toLowerCase() : "";
  const container = extension === "m3u8" ? "HLS" : (query.get("container") || extension).toUpperCase();
  const converts = plan.playMethod !== "direct_play";
  const codec = (name: string) => (converts ? (query.get(name) ?? "").replace(/,/g, ", ") : "");
  const bits = (Number(query.get("videobitrate")) || 0) + (Number(query.get("audiobitrate")) || 0);
  return {
    method: METHODS[plan.playMethod],
    // A user and password can be part of an address too.
    address: address.replace(/^(https?:\/\/)[^/@]*@/, "$1"),
    container,
    videoCodec: codec("videocodec"),
    audioCodec: codec("audiocodec"),
    bitrate: converts && bits ? `${(bits / 1_000_000).toFixed(1)} Mbps at most` : "",
    reasons: (query.get("transcodereasons") ?? "").split(",").filter(Boolean).map(words).join(", "),
  };
}
