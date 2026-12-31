import { batch, cleanup, computed, signal } from "nsh";
import { errorText } from "../data/bridge";
import { persistedSignal } from "../data/persisted";
import { invalidateData, type PlayRequest, source } from "../store";
import type { Chapter, PlaybackEvent, PlaybackPlan, Segment, Track, Trickplay } from "../types";
import { type Playable, playableUrl } from "./localPlaylist";
import { type Cue, cueAt, parseVtt } from "./vtt";

const PROGRESS_EVERY_MS = 10_000;
/** How long the player may still report the old position after a seek. */
const SEEK_SETTLE_MS = 2000;
const MESSAGE_MS = 5000;
const SEGMENT_TAIL_MS = 1000;
/** A server may need a while to start transcoding. */
const LOAD_TIMEOUT_MS = 45_000;

const UNPLAYABLE = "This video couldn't be played. The file may be damaged, or in a format this device can't open.";
const MISSING_PLUGIN =
  "This computer is missing a GStreamer plug-in the video needs. The gst-plugins-good and gst-libav packages cover most files.";

/** Subtitles made of pictures. Only the server can draw them, into the video. */
const IMAGE_CODECS = new Set(["pgssub", "pgs", "dvdsub", "dvbsub", "vobsub", "hdmv_pgs_subtitle", "dvd_subtitle"]);
const isImage = (track: Track | undefined) => !!track && IMAGE_CODECS.has(track.codec.toLowerCase());

const QUALITY_KEY = "finsh.quality";

interface QualityPreset {
  value: number;
  /** Nominal tier height (2160, 1080, 720, 480) for filtering against source dimensions. */
  tierHeight: number;
  title: string;
}

const QUALITY_PRESETS: QualityPreset[] = [
  { value: 0, tierHeight: 0, title: "Auto (Original)" },
  { value: 120_000_000, tierHeight: 2160, title: "4K · 120 Mbps" },
  { value: 80_000_000, tierHeight: 2160, title: "4K · 80 Mbps" },
  { value: 40_000_000, tierHeight: 2160, title: "4K · 40 Mbps" },
  { value: 20_000_000, tierHeight: 1080, title: "1080p · 20 Mbps" },
  { value: 10_000_000, tierHeight: 1080, title: "1080p · 10 Mbps" },
  { value: 6_000_000, tierHeight: 720, title: "720p · 6 Mbps" },
  { value: 3_000_000, tierHeight: 720, title: "720p · 3 Mbps" },
  { value: 1_500_000, tierHeight: 480, title: "480p · 1.5 Mbps" },
];

export const QUALITY_OPTIONS: { value: number; title: string }[] = QUALITY_PRESETS.map(({ value, title }) => ({
  value,
  title,
}));

/** Maps actual pixel dimensions (including 2.39:1 letterbox crops like 3840x1600) to a nominal tier height. */
function sourceTierHeight(width?: number, height?: number): number | undefined {
  if (!width && !height) return undefined;
  const w = width ?? 0;
  const h = height ?? 0;
  if (w >= 3600 || h >= 2000) return 2160;
  if (w >= 1800 || h >= 1000) return 1080;
  if (w >= 1200 || h >= 700) return 720;
  return 480;
}

function tierLabel(tierHeight: number): string {
  return tierHeight >= 2160 ? "4K" : `${tierHeight}p`;
}

function formatMbps(bps: number): string {
  const mbps = bps / 1_000_000;
  return mbps >= 10 ? `${Math.round(mbps)} Mbps` : `${mbps.toFixed(1)} Mbps`;
}

/** Quality menu options tailored to the active media source's resolution and bitrate. */
export function qualityOptionsFor(
  plan: PlaybackPlan | null,
  activeQuality = 0,
): { value: number; title: string }[] {
  const tier = sourceTierHeight(plan?.sourceWidth, plan?.sourceHeight);
  const sourceBitrate = plan?.sourceBitrateBps && plan.sourceBitrateBps > 0 ? plan.sourceBitrateBps : undefined;

  const autoParts: string[] = [];
  if (tier) autoParts.push(tierLabel(tier));
  if (sourceBitrate) autoParts.push(formatMbps(sourceBitrate));
  const autoTitle = autoParts.length ? `Auto (${autoParts.join(" · ")})` : "Auto (Original)";

  return QUALITY_PRESETS.flatMap((preset) => {
    if (preset.value === 0) return [{ value: 0, title: autoTitle }];
    if (preset.value === activeQuality) return [{ value: preset.value, title: preset.title }];
    if (tier !== undefined && preset.tierHeight > tier) return [];
    if (sourceBitrate !== undefined && preset.value >= sourceBitrate) return [];
    return [{ value: preset.value, title: preset.title }];
  });
}

const preferredQuality = persistedSignal<number>(QUALITY_KEY, 0, (raw) => {
  const saved = Number(raw);
  return QUALITY_OPTIONS.some((opt) => opt.value === saved) ? saved : undefined;
});
void preferredQuality.load();

/**
 * One playback of one item: negotiates the stream, follows the `<Video>` that
 * plays it and reports to the server. `seekTo` moves that video, in seconds.
 */
export function createPlayback(
  request: PlayRequest,
  seekTo: (seconds: number) => void,
  options?: { nativeTracks?: () => boolean },
) {
  const nativeTracks = options?.nativeTracks ?? (() => false);
  const library = source();
  const plan = signal<PlaybackPlan | null>(null);
  const url = signal("");
  const status = signal<"loading" | "ready" | "error">("loading");
  const error = signal("");
  const message = signal("");
  const positionMs = signal(request.startMs);
  const durationMs = signal(0);
  const paused = signal(false);
  const buffering = signal(false);
  const audio = signal<number | null>(null);
  const subtitle = signal<number | null>(null);
  const quality = signal<number>(preferredQuality());
  const cues = signal<Cue[]>([]);
  const cueCache = new Map<number, Cue[]>();
  const chapters = signal<Chapter[]>([]);
  const segments = signal<Segment[]>([]);
  const trickplay = signal<Trickplay | undefined>(undefined);

  let run = 0;
  let cueRun = 0;
  let swapInFlight = 0;
  let disposed = false;
  let started = false;
  let ended = false;
  let dirty = false;
  /** The default tracks were picked. From then on the choice is the user's. */
  let chosen = false;
  /** Last confirmed track/quality selection, used to roll back refused swaps safely. */
  let confirmed = { audio: null as number | null, subtitle: null as number | null, quality: quality() };
  /** Retained across retries so burned-in subtitle state survives `plan.set(null)`. */
  let lastSubtitleTracks: Track[] = [];
  let lastPlayMethod: PlaybackPlan["playMethod"] | undefined;
  let settling: { targetMs: number; until: number } | undefined;
  let file: Playable | undefined;
  let playlistAbort: AbortController | undefined;
  let cueAbort: AbortController | undefined;
  let loadTimer: ReturnType<typeof setTimeout> | undefined;
  let messageTimer: ReturnType<typeof setTimeout> | undefined;

  function say(text: string) {
    clearTimeout(messageTimer);
    message.set(text);
    messageTimer = setTimeout(() => message.set(""), MESSAGE_MS);
  }

  // Reports go out one at a time, so "stopped" can't overtake "progress".
  let reports: Promise<void> = Promise.resolve();
  function report(event: PlaybackEvent) {
    const current = plan();
    if (!current || (event !== "start" && !started)) return;
    started = event !== "stopped";
    if (!current.playSessionId.startsWith("demo-")) dirty = true;
    const snapshot = {
      plan: current,
      positionMs: positionMs(),
      isPaused: paused(),
      audioIndex: audio(),
      subtitleIndex: subtitle(),
    };
    // A lost report costs a little progress. It must never interrupt the video.
    reports = reports.then(() => library.report(event, snapshot)).catch(() => {});
  }

  function settleLoad() {
    clearTimeout(loadTimer);
    playlistAbort?.abort();
    playlistAbort = undefined;
    file?.release();
    file = undefined;
  }

  function fail(text: string) {
    settleLoad();
    report("stopped");
    batch(() => {
      status.set("error");
      error.set(text);
      buffering.set(false);
    });
  }

  async function loadCues(current: PlaybackPlan, index: number) {
    const id = ++cueRun;
    cueAbort?.abort();
    const cached = cueCache.get(index);
    if (cached) {
      cues.set(cached);
      return;
    }
    const controller = new AbortController();
    cueAbort = controller;
    try {
      const text = await library.subtitles(current, index, controller.signal);
      const parsed = parseVtt(text);
      cueCache.set(index, parsed);
      if (id === cueRun && !disposed) cues.set(parsed);
    } catch {
      if (id !== cueRun || disposed) return;
      cues.set([]);
      if (swapInFlight === 0 && subtitle() === index) {
        subtitle.set(null);
        confirmed.subtitle = null;
      }
      say("Couldn't load those subtitles.");
    }
  }

  /** Asks for a stream with these tracks and bitrate cap. Nothing if it failed or a newer request took over. */
  async function resolve(
    audioIndex: number | undefined,
    burnIn: number | null,
    bitrateBps = quality(),
  ): Promise<PlaybackPlan | undefined> {
    const id = ++run;
    try {
      const next = await library.plan(
        request.itemId,
        positionMs(),
        audioIndex,
        burnIn,
        bitrateBps > 0 ? bitrateBps : undefined,
      );
      return id === run && !disposed ? next : undefined;
    } catch (cause) {
      if (id === run && !disposed) fail(errorText(cause));
      return undefined;
    }
  }

  async function show(next: PlaybackPlan) {
    const id = ++run;
    ended = false;
    lastSubtitleTracks = next.subtitleTracks;
    lastPlayMethod = next.playMethod;
    settleLoad();
    report("stopped");
    batch(() => {
      plan.set(next);
      status.set("loading");
      error.set("");
      if (next.durationMs) durationMs.set(next.durationMs);
    });
    const controller = new AbortController();
    playlistAbort = controller;
    loadTimer = setTimeout(() => fail("The video took too long to start."), LOAD_TIMEOUT_MS);
    try {
      const playable = await playableUrl(next.streamUrl, controller.signal);
      if (id !== run || disposed) return playable.release();
      file = playable;
      url.set(playable.url);
    } catch {
      // Whatever stopped it has said why.
      if (id === run && !disposed && !controller.signal.aborted) fail("Couldn't get the stream from the server.");
    }
  }

  /** Chapters and preview pictures are a nicety: without them the player is as good as before. */
  async function loadExtras(current: PlaybackPlan) {
    chapters.set(current.chapters);
    const detail = await library.detail(request.itemId).catch(() => undefined);
    if (disposed || !detail) return;
    batch(() => {
      if (!current.chapters.length) chapters.set(detail.chapters);
      trickplay.set(detail.trickplay);
    });
  }

  /** So are the stretches to skip. Servers before 10.10 don't know them. */
  async function loadSegments() {
    const list = await library.segments(request.itemId).catch(() => []);
    if (!disposed) segments.set(list.filter((segment) => segment.kind !== "unknown"));
  }

  async function open() {
    const burn = burnedIn();
    ended = false;
    batch(() => {
      status.set("loading");
      error.set("");
      plan.set(null);
      url.set("");
    });
    let next = await resolve(audio() ?? undefined, burn);
    if (!next) return;
    lastSubtitleTracks = next.subtitleTracks;
    lastPlayMethod = next.playMethod;
    if (!chosen) {
      chosen = true;
      const pick = (tracks: Track[]) => tracks.find((track) => track.isDefault);
      audio.set((pick(next.audioTracks) ?? next.audioTracks[0])?.index ?? null);
      const captions = pick(next.subtitleTracks);
      if (captions) subtitle.set(captions.index);
      const handlesNativeSub =
        nativeTracks() && next.playMethod === "direct_play" && !captions?.isExternal;
      if (!handlesNativeSub) {
        if (isImage(captions)) {
          next = await resolve(audio() ?? undefined, subtitle());
          if (!next) return;
          lastSubtitleTracks = next.subtitleTracks;
          lastPlayMethod = next.playMethod;
          if (next.playMethod !== "transcode") subtitle.set(null);
        } else if (captions) {
          void loadCues(next, captions.index);
        }
      }
      confirmed = { audio: audio(), subtitle: subtitle(), quality: quality() };
      void loadExtras(next);
      void loadSegments();
    }
    await show(next);
  }

  const track = (tracks: Track[] | undefined, index: number | null) => tracks?.find((item) => item.index === index);
  const isNativeSub = (activePlan: PlaybackPlan | null, subTrack: Track | undefined) =>
    nativeTracks() && activePlan?.playMethod === "direct_play" && !subTrack?.isExternal;

  /** The subtitle track the server draws into the video, if one is on. */
  const burnedIn = () => {
    const activeMethod = plan()?.playMethod ?? lastPlayMethod;
    const subTrack = track(plan()?.subtitleTracks ?? lastSubtitleTracks, subtitle());
    if (nativeTracks() && (activeMethod === "direct_play" || (activeMethod === undefined && quality() === 0)) && !subTrack?.isExternal) {
      return null;
    }
    return isImage(subTrack) ? subtitle() : null;
  };

  /** Swaps to a stream with other tracks or bitrate in place. Says so when the server answers with the same one. */
  async function swap(
    audioIndex: number | null,
    subtitleIndex: number | null,
    bitrateBps: number,
    refusal: string,
  ) {
    const current = plan();
    if (!current) return;
    const targetSub = track(current.subtitleTracks, subtitleIndex);
    const tryNativeDirect = nativeTracks() && bitrateBps === 0 && !targetSub?.isExternal;
    let burn = !tryNativeDirect && isImage(targetSub) ? subtitleIndex : null;
    batch(() => {
      audio.set(audioIndex);
      subtitle.set(subtitleIndex);
      quality.set(bitrateBps);
      buffering.set(true);
    });
    swapInFlight++;
    let next: PlaybackPlan | undefined;
    try {
      next = await resolve(audioIndex ?? undefined, burn, bitrateBps);
      // If we tried Direct Play without burn-in for an image subtitle on native mpv
      // and Jellyfin still returned non-direct_play, re-resolve with burn-in.
      if (next && tryNativeDirect && isImage(targetSub) && next.playMethod !== "direct_play") {
        burn = subtitleIndex;
        next = await resolve(audioIndex ?? undefined, burn, bitrateBps);
      }
    } finally {
      swapInFlight--;
    }
    if (!next) return;
    // Only a transcode has the subtitles in its picture (unless native mpv handles embedded tracks).
    const handlesNativeSub = isNativeSub(next, track(next.subtitleTracks, subtitleIndex));
    const drawn = burn === null || next.playMethod === "transcode" || handlesNativeSub;
    const qualityChanged = confirmed.quality !== bitrateBps;
    if (drawn && next.streamUrl !== current.streamUrl) {
      confirmed = { audio: audioIndex, subtitle: subtitleIndex, quality: bitrateBps };
      if (qualityChanged) preferredQuality.set(bitrateBps);
      if (handlesNativeSub || subtitleIndex === null || isImage(track(next.subtitleTracks, subtitleIndex))) {
        cueRun++;
        cueAbort?.abort();
        cues.set([]);
      } else {
        void loadCues(next, subtitleIndex);
      }
      return show(next);
    }
    // Already Direct Playing the original file under the newly chosen bitrate ceiling.
    if (
      qualityChanged &&
      audioIndex === confirmed.audio &&
      subtitleIndex === confirmed.subtitle &&
      next.playMethod === "direct_play" &&
      next.streamUrl === current.streamUrl
    ) {
      confirmed = { ...confirmed, quality: bitrateBps };
      preferredQuality.set(bitrateBps);
      buffering.set(false);
      return;
    }
    const fallback = confirmed;
    batch(() => {
      audio.set(fallback.audio);
      subtitle.set(fallback.subtitle);
      quality.set(fallback.quality);
      buffering.set(false);
    });
    if (fallback.subtitle === null || isImage(track(current.subtitleTracks, fallback.subtitle))) {
      cueRun++;
      cueAbort?.abort();
      cues.set([]);
    } else if (fallback.subtitle !== burn && !cues().length) {
      void loadCues(current, fallback.subtitle);
    }
    say(refusal);
  }

  function seek(ms: number) {
    ended = false;
    const targetMs = Math.max(0, durationMs() ? Math.min(ms, durationMs() - 500) : ms);
    positionMs.set(targetMs);
    if (status() !== "ready") return; // `onLoad` starts from here.
    settling = { targetMs, until: Date.now() + SEEK_SETTLE_MS };
    seekTo(targetMs / 1000);
    report("progress");
  }

  const timer = setInterval(() => {
    if (status() === "ready" && !paused() && !ended) report("progress");
  }, PROGRESS_EVERY_MS);

  cleanup(() => {
    disposed = true;
    cueAbort?.abort();
    cueAbort = undefined;
    settleLoad();
    clearInterval(timer);
    clearTimeout(messageTimer);
    report("stopped");
    // Home and Detail show the new progress once the server has it.
    if (dirty) void reports.then(invalidateData);
  });

  void open();

  return {
    plan: () => plan(),
    /** What the `<Video>` opens. Empty while there's nothing to open. */
    url: () => url(),
    status: () => status(),
    error: () => error(),
    message: () => message(),
    positionMs: () => positionMs(),
    durationMs: () => durationMs(),
    paused: () => paused(),
    waiting: () => status() === "loading" || (status() === "ready" && buffering()),
    audio: () => audio(),
    subtitle: () => subtitle(),
    quality: () => quality(),
    /** The server draws the subtitles into the video. */
    burnsIn: () => burnedIn() !== null,
    /** In order, and within the video. One alone says nothing, so it's left out. */
    chapters: computed(() => {
      const inside = chapters().filter((chapter) => chapter.startMs < durationMs());
      return inside.length > 1 ? inside : [];
    }),
    trickplay: () => trickplay(),
    previewSheet: (pictures: Trickplay, sheet: number) => library.previewSheet(request.itemId, pictures, sheet),
    /** The stretch to skip that's playing now. Its last moments aren't worth a button. */
    segment: computed(() => {
      const now = positionMs();
      return segments().find((segment) => segment.startMs <= now && now < segment.endMs - SEGMENT_TAIL_MS);
    }),
    caption: computed(() => cueAt(cues(), positionMs())),

    retry: () => void open(),
    pauseForClose() {
      paused.set(true);
    },
    stop() {
      disposed = true;
      cueAbort?.abort();
      cueAbort = undefined;
      settleLoad();
      clearInterval(timer);
      clearTimeout(messageTimer);
      batch(() => {
        paused.set(true);
        url.set("");
      });
      report("stopped");
    },
    togglePaused() {
      if (status() !== "ready") return;
      const nextPaused = !paused();
      if (!nextPaused) ended = false;
      paused.set(nextPaused);
      report("progress");
    },
    setPaused(nextPaused: boolean) {
      if (status() !== "ready" || paused() === nextPaused) return;
      if (!nextPaused) ended = false;
      paused.set(nextPaused);
      report("progress");
    },
    seek,
    skip: (ms: number) => seek(positionMs() + ms),
    setAudio(index: number) {
      if (index === audio()) return;
      const current = plan();
      if (nativeTracks() && current?.playMethod === "direct_play") {
        audio.set(index);
        confirmed.audio = index;
        report("progress");
        return;
      }
      void swap(index, subtitle(), quality(), "This stream can't switch audio on this device.");
    },
    setQuality(bitrateBps: number) {
      if (bitrateBps === quality()) return;
      void swap(audio(), subtitle(), bitrateBps, "This stream can't change quality on this device.");
    },
    setSubtitle(index: number | null) {
      const current = plan();
      if (!current || index === subtitle()) return;
      const targetSub = track(current.subtitleTracks, index);
      if (isNativeSub(current, targetSub)) {
        cueRun++;
        cueAbort?.abort();
        cues.set([]);
        subtitle.set(index);
        confirmed.subtitle = index;
        report("progress");
        return;
      }
      const wasBurnedIn = burnedIn() !== null;
      const image = isImage(track(current.subtitleTracks, index));
      cueRun++;
      cueAbort?.abort();
      if (index === null || image) cues.set([]);
      if (index !== null && !image) void loadCues(current, index);
      if (image || wasBurnedIn) {
        void swap(audio(), index, quality(), "This stream can't change those subtitles on this device.");
      } else {
        subtitle.set(index);
        confirmed.subtitle = index;
        report("progress");
      }
    },

    onLoad(durationSeconds: number) {
      ended = false;
      settleLoad();
      // A file shorter than the server said starts over rather than at its end.
      const nextDurationMs =
        durationSeconds > 0 && Number.isFinite(durationSeconds) ? durationSeconds * 1000 : durationMs();
      const targetMs = nextDurationMs > 0 && positionMs() >= nextDurationMs ? 0 : positionMs();
      batch(() => {
        if (durationSeconds > 0 && Number.isFinite(durationSeconds)) durationMs.set(nextDurationMs);
        positionMs.set(targetMs);
        status.set("ready");
        buffering.set(false);
      });
      settling = undefined;
      if (targetMs) {
        settling = { targetMs, until: Date.now() + SEEK_SETTLE_MS };
        seekTo(targetMs / 1000);
      }
      report("start");
    },
    onProgress(seconds: number) {
      if (status() !== "ready") return;
      const ms = seconds * 1000;
      if (settling) {
        if (Math.abs(ms - settling.targetMs) > 1500 && Date.now() < settling.until) return;
        settling = undefined;
      }
      positionMs.set(ms);
    },
    onBuffer: (value: boolean) => buffering.set(value),
    onError: (detail: string) => fail(/plug-in/.test(detail) ? MISSING_PLUGIN : UNPLAYABLE),
    /** Counts as watched to the end. */
    onEnd() {
      ended = true;
      positionMs.set(durationMs());
      report("stopped");
    },
  };
}

export type Playback = ReturnType<typeof createPlayback>;
