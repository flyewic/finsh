import { expect, test } from "nsh/test";
import { BridgeError, databaseLinks, decode, decodeResult, errorText, reportJson, rewriteFractions, toAccount, toItem, toPlan } from "./bridge";

const images = {
  primary: (id: string, tag: string, width: number) => `primary/${id}/${tag}/${width}`,
  backdrop: (id: string, tag: string, width: number) => `backdrop/${id}/${tag}/${width}`,
};

const wireEpisode = {
  id: "ep",
  title: "Half Loop",
  subtitle: "Severance",
  kind: "episode" as const,
  year: null,
  runtime_ms: 3_300_000,
  resume_ms: 60_000,
  played: false,
  is_favorite: false,
  unplayed_count: null,
  series_id: "ser",
  overview: "The team trains Helly.",
  season_number: 1,
  episode_number: 2,
  primary_image_tag: "p",
  backdrop_image_tag: "b",
};

test("decode unwraps data and throws readable errors", () => {
  expect(decode('{"ok":"true","data":[1]}')).toEqual([1]);
  let caught: unknown;
  try {
    decode('{"ok":"false","error":"network error: io: Connection refused"}');
  } catch (error) {
    caught = error;
  }
  expect(caught instanceof BridgeError).toBe(true);
  expect(errorText(caught)).toBe("Couldn't reach the server. Check the address and your connection.");
  expect(errorText(new TypeError("x is undefined"))).toBe("Something went wrong. Try again.");
});

test("decode keeps fractions, and text that looks like one", () => {
  const data = decode('{"ok":"true","data":[8.5,-0.25,1.5e3,0.05,"v1.2 \\"3.4\\"",7]}');
  expect(data).toEqual([8.5, -0.25, 1500, 0.05, 'v1.2 "3.4"', 7]);
});

test("rewriteFractions handles 22+ digit numbers and zero fractions without breaking JSON", () => {
  const raw = '{"big":1234567890123456789012.5,"neg":-1234567890123456789012.75,"zero":0.00,"tiny":-0.05,"str":"1.2"}';
  const rewritten = rewriteFractions(raw);
  expect(rewritten).toBe(
    '{"big":12345678901234567890125e-1,"neg":-123456789012345678901275e-2,"zero":0e-2,"tiny":-5e-2,"str":"1.2"}',
  );
  expect(JSON.parse(rewritten)).toEqual({
    big: Number("1234567890123456789012.5"),
    neg: Number("-1234567890123456789012.75"),
    zero: 0,
    tiny: -0.05,
    str: "1.2",
  });
});

test("decodeResult returns typed Result with structured error codes", () => {
  const good = decodeResult<number[]>('{"ok":"true","data":[1,2]}');
  expect(good).toEqual({ ok: true, value: [1, 2] });

  const bad = decodeResult('{"ok":"false","error":"network error: io: Connection refused"}');
  expect(bad.ok).toBe(false);
  if (!bad.ok) {
    expect(bad.error.code).toBe("network");
    expect(bad.error.message).toBe("Couldn't reach the server. Check the address and your connection.");
  }

  const invalid = decodeResult("{not json");
  expect(invalid.ok).toBe(false);
  if (!invalid.ok) {
    expect(invalid.error.code).toBe("protocol");
  }
});

test("decode rejects malformed envelopes", () => {
  for (const bad of ["null", "42", "{}", '{"ok":"false"}', '{"ok":"maybe"}']) {
    let caught: unknown;
    try {
      decode(bad);
    } catch (error) {
      caught = error;
    }
    expect(caught instanceof BridgeError).toBe(true);
  }
});

test("an episode's still is its wide picture", () => {
  const item = toItem(wireEpisode, images);
  expect(item.wideUrl).toBe("primary/ep/p/300");
  expect(item.seasonNumber).toBe(1);
  expect(item.seriesId).toBe("ser");
  expect(item.overview).toBe("The team trains Helly.");
  expect(item.year).toBeUndefined();
  expect(toItem({ ...wireEpisode, kind: "series" }, images).wideUrl).toBe("backdrop/ep/b/720");
  expect(toItem({ ...wireEpisode, primary_image_tag: null }, images).posterUrl).toBeUndefined();
});

test("reports carry whole milliseconds in the bridge's field names", () => {
  const plan = toPlan({
    item_id: "ep",
    play_session_id: "ps",
    media_source_id: "ms",
    play_method: "direct_play",
    stream_url: "http://server/stream.mp4",
    duration_ms: 1000,
    audio_tracks: [],
    subtitle_tracks: [],
    chapters: [{ name: "Opening", start_ms: 0 }],
    source_width: null,
    source_height: null,
    source_bitrate_bps: null,
  });
  const report = { plan, positionMs: 1234.56, isPaused: true, audioIndex: 1, subtitleIndex: null };
  expect(JSON.parse(reportJson(report))).toEqual({
    item_id: "ep",
    media_source_id: "ms",
    play_session_id: "ps",
    play_method: "direct_play",
    position_ms: 1235,
    is_paused: true,
    audio_stream_index: 1,
    subtitle_stream_index: null,
  });
});

test("database links follow the kind and skip what can't be linked", () => {
  const ids = { Imdb: "tt2543164", TMDB: "329865", Zap2It: "x" };
  expect(databaseLinks("movie", ids)).toEqual([
    { label: "IMDb", url: "https://www.imdb.com/title/tt2543164/" },
    { label: "TMDB", url: "https://www.themoviedb.org/movie/329865" },
  ]);
  expect(databaseLinks("series", { Tmdb: "95396" })[0]!.url).toBe("https://www.themoviedb.org/tv/95396");
  expect(databaseLinks("episode", { Tmdb: "1", Tvdb: "2" })).toEqual([]);
  expect(databaseLinks("movie", { Imdb: "../a?b" })[0]!.url).toBe("https://www.imdb.com/title/..%2Fa%3Fb/");
});

test("accounts are told apart by server and user", () => {
  const wire = { server: { id: "s", name: "Home", base_url: "https://a.example/" }, user_id: "u", username: "Ada", avatar_tag: "t" };
  const account = toAccount(wire);
  expect(account.id).toBe("s:u");
  expect(account.avatarUrl).toBe("https://a.example/Users/u/Images/Primary?tag=t&maxWidth=320");
  expect(toAccount({ ...wire, avatar_tag: null }).avatarUrl).toBe(undefined);
});
