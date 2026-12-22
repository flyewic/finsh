import { expect, test } from "nsh/test";
import { relocatePlaylist } from "./localPlaylist";

const URL = "http://server:8096/jf/videos/x/master.m3u8?api_key=k";

test("names the variants and renditions of a master playlist by full URL", () => {
  const master = `#EXTM3U
#EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID="s",URI="subs/3.m3u8"
#EXT-X-STREAM-INF:BANDWIDTH=2000
main.m3u8?api_key=k
`;
  expect(relocatePlaylist(master, URL)).toBe(`#EXTM3U
#EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID="s",URI="http://server:8096/jf/videos/x/subs/3.m3u8"
#EXT-X-STREAM-INF:BANDWIDTH=2000
http://server:8096/jf/videos/x/main.m3u8?api_key=k
`);
});

test("wraps a playlist of segments as the only variant", () => {
  expect(relocatePlaylist("#EXTM3U\n#EXTINF:10,\n0.ts\n", URL)).toBe(
    `#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1\n${URL}\n`,
  );
});

test("rejects non-http(s) URIs in playlists", () => {
  const fileVariant = `#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=2000\nfile:///etc/passwd\n`;
  expect(() => relocatePlaylist(fileVariant, URL)).toThrow();

  const fileMedia = `#EXTM3U\n#EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID="s",URI="file:///etc/passwd"\n#EXT-X-STREAM-INF:BANDWIDTH=2000\nmain.m3u8\n`;
  expect(() => relocatePlaylist(fileMedia, URL)).toThrow();

  const dataVariant = `#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=2000\ndata:text/plain,hi\n`;
  expect(() => relocatePlaylist(dataVariant, URL)).toThrow();

  expect(() => relocatePlaylist("#EXTM3U\n#EXTINF:10,\n0.ts\n", "file:///tmp/a.m3u8")).toThrow();
});
