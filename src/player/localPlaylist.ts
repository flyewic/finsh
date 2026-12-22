// GTK hands GStreamer the bytes of a playlist without its address, so relative
// segment URLs lead nowhere and HLS never starts. A local playlist that names the
// server's by full URL plays. Other platforms take the stream URL as it is.
import { mkdir, readdir, unlink, writeFile } from "fs/promises";
import { platform } from "nsh";
import { isSafeHttpUrl } from "../format";

const safeAbsolute = (uri: string, base: string): string => {
  const resolved = new URL(uri, base).href;
  if (!isSafeHttpUrl(resolved)) throw new Error(`Refused unsafe playlist URI: ${uri}`);
  return resolved;
};

/** `playlist`, found at `url`, rewritten so it plays from anywhere. */
export function relocatePlaylist(playlist: string, url: string): string {
  const absolute = (uri: string) => safeAbsolute(uri, url);
  if (!playlist.includes("#EXT-X-STREAM-INF")) {
    return `#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1\n${absolute(url)}\n`;
  }
  return playlist
    .split(/\r?\n/)
    .map((line) =>
      line.startsWith("#") || !line.trim()
        ? line.replace(/URI="([^"]+)"/g, (_, uri: string) => `URI="${absolute(uri)}"`)
        : absolute(line.trim()),
    )
    .join("\n");
}

export interface Playable {
  url: string;
  /** Call once the video has loaded, or won't. */
  release: () => void;
}

let count = 0;
let cleaned = false;

async function cleanStalePlaylists(folder: string) {
  try {
    const entries = await readdir(folder);
    await Promise.all(
      entries
        .filter((name) => name.endsWith(".m3u8"))
        .map((name) => unlink(`${folder}/${name}`).catch(() => {})),
    );
  } catch {
    // Ignore cleanup errors on startup.
  }
}

const fileUrl = (path: string) => `file://${path.split("/").map(encodeURIComponent).join("/")}`;

/** A URL this platform's player can open for `streamUrl`. */
export async function playableUrl(streamUrl: string, signal?: AbortSignal): Promise<Playable> {
  const { cacheDir } = process;
  if (platform.os !== "linux" || !cacheDir || !/\.m3u8(\?|$)/.test(streamUrl)) return { url: streamUrl, release: () => {} };
  const response = await fetch(streamUrl, { signal });
  if (!response.ok) throw new Error(`The playlist answered ${response.status}`);
  // The URLs carry the access token: only this user may read them, and not for long.
  const folder = `${cacheDir}/streams`;
  await mkdir(folder, { recursive: true, mode: 0o700 });
  if (!cleaned) {
    cleaned = true;
    await cleanStalePlaylists(folder);
  }
  const path = `${folder}/${Date.now()}-${++count}.m3u8`;
  await writeFile(path, relocatePlaylist(await response.text(), streamUrl));
  return { url: fileUrl(path), release: () => void unlink(path).catch(() => {}) };
}
