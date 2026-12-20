// GTK hands GStreamer the bytes of a playlist without its address, so relative
// segment URLs lead nowhere and HLS never starts. A local playlist that names the
// server's by full URL plays. Other platforms take the stream URL as it is.
import { mkdir, unlink, writeFile } from "fs/promises";
import { platform } from "nsh";

/** `playlist`, found at `url`, rewritten so it plays from anywhere. */
export function relocatePlaylist(playlist: string, url: string): string {
  const absolute = (uri: string) => new URL(uri, url).href;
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

/** A URL this platform's player can open for `streamUrl`. */
export async function playableUrl(streamUrl: string, signal?: AbortSignal): Promise<Playable> {
  const { cacheDir } = process;
  if (platform.os !== "linux" || !cacheDir || !/\.m3u8(\?|$)/.test(streamUrl)) return { url: streamUrl, release: () => {} };
  const response = await fetch(streamUrl, { signal });
  if (!response.ok) throw new Error(`The playlist answered ${response.status}`);
  // The URLs carry the access token: only this user may read them, and not for long.
  const folder = `${cacheDir}/streams`;
  await mkdir(folder, { recursive: true, mode: 0o700 });
  const path = `${folder}/${Date.now()}-${++count}.m3u8`;
  await writeFile(path, relocatePlaylist(await response.text(), streamUrl));
  return { url: `file://${encodeURI(path)}`, release: () => void unlink(path).catch(() => {}) };
}
