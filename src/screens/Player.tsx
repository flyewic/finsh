import {
  batch,
  cleanup,
  computed,
  effect,
  keymap,
  platform,
  screenReaderEnabled,
  signal,
  Text,
  untracked,
  Video,
  View,
} from "nsh";
import { Slider } from "nsh/base";
import { currentWindow, isAvailable as hasWindows } from "nsh/desktop";
import { persistedSignal } from "../data/persisted";
import { episodeCode, clock } from "../format";
import { InfoPanel } from "../player/InfoPanel";
import { launchExternalMpv, pollExternalMpvStatus, stopExternalMpv, useEmbeddedMpv, useExternalMpv } from "../player/backend";
import { clearSystemMedia, updateSystemMedia } from "../player/mediaSession";
import { MpvNativeVideo } from "../player/MpvNativeVideo";
import { pauseMusic, restoreMusicMediaSession } from "../player/music";
import { createPlayback, qualityOptionsFor } from "../player/playback";
import { SeekPreview } from "../player/SeekPreview";
import { TrackMenu } from "../player/TrackMenu";
import { loadAdjacentEpisodes } from "../player/upNext";
import { WindowBar } from "../shell/WindowBar";
import { type PlayRequest, playReplace, rootNav, session, source } from "../store";
import { bindArrows, FocusScope, moveFocus, releaseFocus } from "../focus";
import { isCompact, isTv, scale } from "../layout";
import type { MediaItem, SegmentKind } from "../types";
import { pageInset } from "../theme";
import { Artwork } from "../ui/Artwork";
import { Button, focusRing } from "../ui/Button";
import { Icon, type IconName } from "../ui/Icon";
import { Spinner } from "../ui/Status";
import { Press } from "../ui/Press";

/** Stays on from one video to the next. */
const infoShown = signal(false);

const HIDE_AFTER_MS = 3000;
const SKIP_MS = 10_000;
const UP_NEXT_LEAD_MS = 20_000;
const UP_NEXT_COUNTDOWN_S = 10;
const NO_SUBTITLES = -1;
const skipLabel: Record<SegmentKind, string> = {
  intro: "Skip Intro",
  outro: "Skip Credits",
  recap: "Skip Recap",
  preview: "Skip Preview",
  commercial: "Skip Ad",
  unknown: "Skip",
};

function HudButton(props: { icon: IconName; label: string; keys?: string; hintSide?: "bottom"; onPress: () => void; large?: boolean; testID?: string }) {
  return (
    <Press
      testID={props.testID}
      primary={props.large}
      accessibilityLabel={props.label}
      hint={props.label}
      keys={props.keys}
      hintSide={props.hintSide}
      onPress={props.onPress}
      class={`items-center justify-center rounded-full hover:bg-white/15 active:bg-white/25 ${focusRing} ${props.large ? "size-16" : "size-11"}`}
    >
      <Icon name={props.icon} class={`tint-white ${props.large ? "size-8" : "size-5"}`} />
    </Press>
  );
}

/** Out-of-process `mpv` launcher with 1s JSON-IPC progress sync back to Jellyfin. */
function ExternalMpvPlayer(props: {
  url: string;
  title: string;
  startSec: number;
  onLoad: (duration: number) => void;
  onProgress: (seconds: number) => void;
  onEnd: () => void;
  onError: (message: string) => void;
  onClose: () => void;
}) {
  let disposed = false;
  let loaded = false;
  let finished = false;
  let timer: ReturnType<typeof setInterval> | undefined;

  cleanup(() => {
    disposed = true;
    clearInterval(timer);
    stopExternalMpv(session);
  });

  void launchExternalMpv(session, props.url, props.title, props.startSec)
    .then(() => {
      if (disposed) {
        stopExternalMpv(session);
        return;
      }
      timer = setInterval(() => {
        if (disposed || finished) return;
        try {
          const st = pollExternalMpvStatus(session);
          if (!loaded && st.durationMs > 0) {
            loaded = true;
            props.onLoad(st.durationMs / 1000);
          }
          if (st.positionMs > 0) {
            props.onProgress(st.positionMs / 1000);
          }
          if (st.ended || !st.active) {
            finished = true;
            clearInterval(timer);
            props.onEnd();
          }
        } catch {
          // Ignore transient IPC read errors.
        }
      }, 1000);
    })
    .catch((error) => {
      if (!disposed) props.onError(error instanceof Error ? error.message : String(error));
    });

  return (
    <View class="absolute inset-0 items-center justify-center gap-4 bg-black px-8">
      <Text class="text-lg font-semibold text-white">Playing in external mpv</Text>
      <Text class="text-sm text-white/70">Playback progress is synced back to Jellyfin automatically.</Text>
      <Button
        label="Stop & Return"
        variant="secondary"
        onPress={() => {
          stopExternalMpv(session);
          props.onClose();
        }}
      />
    </View>
  );
}

const VOLUME_KEY = "finsh.volume";
const volume = persistedSignal<number>(VOLUME_KEY, 1, (raw) => {
  const n = Number(raw);
  return Number.isFinite(n) ? Math.max(0, Math.min(1, n)) : undefined;
});
void volume.load();

export function Player(props: { request: PlayRequest }) {
  const { request } = props; // A route's request never changes.
  const active = FocusScope();
  let seekPlayer: ((seconds: number) => void) | null = null;
  const playback = createPlayback(request, (seconds) => seekPlayer?.(seconds), {
    nativeTracks: useEmbeddedMpv,
  });
  const muted = signal(false);
  const size = signal<{ width: number; height: number } | null>(null);
  const stalls = signal(0);
  const scrub = signal<number | null>(null);
  const menus = signal(0);
  const awake = signal(true);
  const prevEpisode = signal<MediaItem | null>(null);
  const nextEpisode = signal<MediaItem | null>(null);
  const upNextDismissed = signal(false);
  const ended = signal(false);
  const countdown = signal<number | null>(null);
  const window = hasWindows ? currentWindow() : undefined;
  const fullScreen = () => window?.state()?.mode === "fullScreen";
  const wasFullScreen = untracked(fullScreen);

  let disposed = false;
  let countdownTimer: ReturnType<typeof setInterval> | undefined;
  if (request.seriesId || request.subtitle) {
    void loadAdjacentEpisodes(source(), request.itemId, request.seriesId).then((adj) => {
      if (disposed) return;
      prevEpisode.set(adj.prev);
      nextEpisode.set(adj.next);
    });
  }

  const goToEpisode = (ep: MediaItem | null) => {
    if (!ep) return;
    clearInterval(countdownTimer);
    playReplace(ep, 0);
  };

  const startUpNextCountdown = () => {
    const next = nextEpisode();
    if (!next || upNextDismissed()) {
      close();
      return;
    }
    ended.set(true);
    countdown.set(UP_NEXT_COUNTDOWN_S);
    clearInterval(countdownTimer);
    countdownTimer = setInterval(() => {
      const remaining = (countdown() ?? 1) - 1;
      if (remaining <= 0) {
        clearInterval(countdownTimer);
        playReplace(next, 0);
      } else {
        countdown.set(remaining);
      }
    }, 1000);
  };

  const cancelUpNextCountdown = () => {
    if (!ended()) return;
    clearInterval(countdownTimer);
    ended.set(false);
    countdown.set(null);
  };

  const dismissUpNext = () => {
    clearInterval(countdownTimer);
    countdown.set(null);
    upNextDismissed.set(true);
    if (ended()) close();
  };

  const upNextVisible = computed(() => {
    const next = nextEpisode();
    if (!next || upNextDismissed()) return false;
    if (ended()) return true;
    if (playback.status() !== "ready") return false;
    if (playback.segment()?.kind === "outro") return true;
    const dur = playback.durationMs();
    return dur > 60_000 && dur - playback.positionMs() <= UP_NEXT_LEAD_MS;
  });

  // The controls stay while there's a reason to look at them, and leave a playing video alone.
  let hideTimer: ReturnType<typeof setTimeout> | undefined;
  function wake() {
    clearTimeout(hideTimer);
    awake.set(true);
    hideTimer = setTimeout(() => awake.set(false), HIDE_AFTER_MS);
  }
  wake();
  const shown = () =>
    awake() ||
    playback.paused() ||
    playback.status() !== "ready" ||
    scrub() !== null ||
    menus() > 0 ||
    screenReaderEnabled();
  effect(() => {
    if (!playback.paused() && playback.status() === "ready") {
      queueMicrotask(() => {
        if (!disposed) wake();
      });
    }
  });

  let closing = false;
  let closeTimer: ReturnType<typeof setTimeout> | undefined;
  const close = () => {
    if (closing) return;
    closing = true;
    // Flush muted=true + paused=true to the live GTK4/GStreamer <Video> before unmounting it.
    muted.set(true);
    playback.pauseForClose();
    closeTimer = setTimeout(() => {
      playback.stop();
      rootNav.pop();
    }, 0);
  };
  const toggleFullScreen = () => window?.setMode(fullScreen() ? "normal" : "fullScreen");
  const mediaOwner = Symbol("finsh.player");
  untracked(pauseMusic);

  cleanup(() => {
    disposed = true;
    clearTimeout(closeTimer);
    clearTimeout(hideTimer);
    clearInterval(countdownTimer);
    if (clearSystemMedia(mediaOwner)) restoreMusicMediaSession();
    if (window && !wasFullScreen && fullScreen()) window.setMode("normal");
  });

  effect(() => {
    const state =
      playback.status() !== "ready" ? "none" : playback.paused() ? "paused" : "playing";
    updateSystemMedia(
      mediaOwner,
      {
        title: request.title,
        artist: request.subtitle ?? null,
      },
      state,
      {
        play: () => {
          cancelUpNextCountdown();
          playback.setPaused(false);
        },
        pause: () => playback.setPaused(true),
        stop: close,
      },
    );
  });

  const bind = (keys: string[], run: () => void) => {
    for (const key of keys) {
      keymap.bind(
        key,
        () => {
          if (!active()) return;
          wake();
          run();
        },
        { when: "notEditing", overFocused: "pointer" },
      );
    }
  };
  bind(["space", "k"], () => {
    cancelUpNextCountdown();
    playback.togglePaused();
  });
  // A remote has one set of arrows: they seek until Down steps into the controls, and Up steps out.
  const inControls = signal(false);
  const skipBack = () => {
    if (menus() > 0) return;
    cancelUpNextCountdown();
    playback.skip(-SKIP_MS);
  };
  const skipForward = () => {
    if (menus() > 0) return;
    cancelUpNextCountdown();
    playback.skip(SKIP_MS);
  };
  bind(isTv() ? ["j"] : ["left", "j"], skipBack);
  bind(isTv() ? ["l"] : ["right", "l"], skipForward);
  const skipSegment = () => {
    const segment = playback.segment();
    if (segment) playback.seek(segment.endMs);
    return !!segment;
  };
  bind(["s"], skipSegment);
  // With the controls out of reach, a remote's Return takes what's on offer.
  if (isTv()) {
    bind(["enter"], () => {
      if (inControls() || !skipSegment()) {
        cancelUpNextCountdown();
        playback.togglePaused();
      }
    });
  }
  bindArrows(
    () => active() && menus() === 0,
    (direction) => {
      wake();
      if (direction === "up") {
        inControls.set(false);
        releaseFocus();
      } else if (inControls()) {
        if (direction !== "down") void moveFocus(direction);
      } else if (direction === "down") {
        inControls.set(true);
        void moveFocus(direction);
      } else {
        cancelUpNextCountdown();
        playback.skip(direction === "left" ? -SKIP_MS : SKIP_MS);
      }
    },
  );
  bind(["m"], () => muted.set(!muted()));
  bind(["shift+p"], () => goToEpisode(prevEpisode()));
  bind(["shift+n"], () => goToEpisode(nextEpisode()));
  const toggleInfo = () => infoShown.set(!infoShown());
  bind(["i"], toggleInfo);
  if (window) bind(["f"], toggleFullScreen);
  bind(["escape"], () => (window && fullScreen() && !wasFullScreen ? toggleFullScreen() : close()));

  /** Clear of the edges some TVs cut off. */
  const edge = () => (isTv() ? { paddingHorizontal: pageInset() } : undefined);

  const positionMs = () => scrub() ?? playback.positionMs();
  const timelineWidth = signal(0);
  const hoverX = signal<number | null>(null);
  /** The moment the thumb is dragged to, or else the one under the mouse. */
  const previewMs = computed(() => {
    const x = hoverX();
    if (scrub() !== null || x === null || !timelineWidth()) return scrub();
    return Math.max(0, Math.min(1, x / timelineWidth())) * playback.durationMs();
  });
  const menuChange = (open: boolean) => {
    wake();
    menus.update((n) => Math.max(0, n + (open ? 1 : -1)));
  };
  const chapterAt = (ms: number) => playback.chapters().findLastIndex((chapter) => chapter.startMs <= ms);
  const currentChapterIndex = computed(() => chapterAt(positionMs()));
  const currentChapter = computed(() => playback.chapters()[currentChapterIndex()]);
  const previewChapter = computed(() => playback.chapters()[chapterAt(previewMs() ?? 0)]);
  const chapterMarkers = computed(() => playback.chapters().slice(1));
  const chapterOptions = computed(() =>
    playback.chapters().map((chapter, i) => ({
      value: i,
      title: `${clock(chapter.startMs)}  ${chapter.name}`,
    })),
  );
  const audioTracks = computed(() => playback.plan()?.audioTracks ?? []);
  const subtitleTracks = computed(() => playback.plan()?.subtitleTracks ?? []);
  const audioOptions = computed(() => audioTracks().map((track) => ({ value: track.index, title: track.title })));
  const subtitleOptions = computed(() => [
    { value: NO_SUBTITLES, title: "Off" },
    ...subtitleTracks().map((track) => ({ value: track.index, title: track.title })),
  ]);
  const qualityOptions = computed(() => qualityOptionsFor(playback.plan(), playback.quality()));
  const mpvAudioTrack = computed(() => {
    if (playback.plan()?.playMethod !== "direct_play") return null;
    const idx = playback.audio();
    if (idx === null) return null;
    const pos = audioTracks().findIndex((t) => t.index === idx);
    return pos >= 0 ? pos + 1 : null;
  });
  const mpvSubtitleTrack = computed(() => {
    if (playback.plan()?.playMethod !== "direct_play") return null;
    const idx = playback.subtitle();
    if (idx === null) return null;
    const embedded = subtitleTracks().filter((t) => !t.isExternal);
    const pos = embedded.findIndex((t) => t.index === idx);
    return pos >= 0 ? pos + 1 : null;
  });

  return (
    <View
      testID="player"
      class="flex-1 bg-black"
      onMouseMove={wake}
      onFocusIn={wake}
      style={{ cursor: shown() ? "default" : "none" }}
    >
      <If when={playback.url()}>
        {(url) => (
          <If
            when={useExternalMpv()}
            else={
              <If
                when={useEmbeddedMpv()}
                else={
                  <Video
                    ref={(node) => {
                      const prev = seekPlayer;
                      if (node) seekPlayer = (seconds) => node.seek(seconds);
                      else if (seekPlayer === prev) seekPlayer = null;
                    }}
                    testID="player-video"
                    src={url()}
                    paused={playback.paused()}
                    muted={muted() || volume() === 0}
                    volume={muted() ? 0 : volume()}
                    class="absolute inset-0 object-contain"
                    onLoad={({ duration, size: pixels }) => {
                      size.set(pixels);
                      playback.onLoad(duration);
                    }}
                    onProgress={({ currentTime }) => playback.onProgress(currentTime)}
                    onBuffer={({ isBuffering }) => {
                      // The first one is the video starting.
                      if (isBuffering && playback.status() === "ready") stalls.update((n) => n + 1);
                      playback.onBuffer(isBuffering);
                    }}
                    onError={({ message }) => playback.onError(message)}
                    onEnd={() => {
                      playback.onEnd();
                      startUpNextCountdown();
                    }}
                  />
                }
              >
                <MpvNativeVideo
                  ref={(node) => {
                    seekPlayer = node ? (seconds) => node.seek(seconds) : null;
                  }}
                  testID="player-video"
                  src={url()}
                  paused={playback.paused()}
                  muted={muted() || volume() === 0}
                  volume={muted() ? 0 : volume()}
                  audioTrack={mpvAudioTrack()}
                  subtitleTrack={mpvSubtitleTrack()}
                  class="absolute inset-0"
                  onLoad={({ duration, size: pixels }) => {
                    if (pixels.width > 0 && pixels.height > 0) size.set(pixels);
                    playback.onLoad(duration);
                  }}
                  onResize={(pixels) => {
                    if (pixels.width > 0 && pixels.height > 0) size.set(pixels);
                  }}
                  onProgress={({ currentTime }) => playback.onProgress(currentTime)}
                  onBuffer={({ isBuffering }) => {
                    if (isBuffering && playback.status() === "ready") stalls.update((n) => n + 1);
                    playback.onBuffer(isBuffering);
                  }}
                  onError={({ message }) => playback.onError(message)}
                  onEnd={() => {
                    playback.onEnd();
                    startUpNextCountdown();
                  }}
                />
              </If>
            }
          >
            <ExternalMpvPlayer
              url={url()}
              title={props.request.title}
              startSec={props.request.startMs / 1000}
              onLoad={(duration) => playback.onLoad(duration)}
              onProgress={(seconds) => playback.onProgress(seconds)}
              onError={(message) => playback.onError(message)}
              onEnd={() => {
                playback.onEnd();
                startUpNextCountdown();
              }}
              onClose={close}
            />
          </If>
        )}
      </If>

      {/* The picture itself: a click pauses, a tap brings up the controls. */}
      <View
        testID="player-surface"
        class="absolute inset-0"
        onPress={() => {
          cancelUpNextCountdown();
          if (platform.desktop) playback.togglePaused();
          if (!platform.desktop && awake()) awake.set(false);
          else wake();
        }}
      />

      <If when={playback.caption()}>
        {(caption) => (
          <View
            class="pointer-events-none absolute inset-x-0 items-center px-6"
            style={{ bottom: (shown() ? 160 : 48) * scale() }}
          >
            <Text
              testID="caption"
              class="rounded-sm bg-black/75 px-3 py-1 text-center text-lg font-medium leading-snug text-white md:text-2xl md:leading-snug"
            >
              {caption()}
            </Text>
          </View>
        )}
      </If>

      <If when={playback.waiting() && playback.status() !== "error"}>
        <View
          role="progressbar"
          accessibilityLabel="Loading video"
          class="pointer-events-none absolute inset-0 items-center justify-center"
        >
          <Spinner class="size-10" />
        </View>
      </If>

      <If when={playback.status() === "error"}>
        <View class="absolute inset-0 items-center justify-center px-6">
          <View role="alert" class="max-w-[440px] items-center gap-3 rounded-lg border border-border-strong bg-card p-6">
            <Icon name="circleAlert" class="size-6 tint-destructive" />
            <Text class="text-center text-base font-semibold text-foreground-strong">Playback stopped</Text>
            <Text class="text-center text-sm text-foreground">{playback.error()}</Text>
            <View class="mt-1 flex-row gap-2">
              <Button label="Close" onPress={close} />
              <Button variant="primary" label="Try Again" onPress={playback.retry} />
            </View>
          </View>
        </View>
      </If>

      {/* Faded rather than removed, so keyboard focus stays where it was. */}
      <View
        testID="player-top"
        class={`absolute inset-x-0 top-0 bg-linear-to-b from-black/80 to-transparent pb-10 transition-opacity duration-200 ${shown() ? "opacity-100" : "pointer-events-none opacity-0"}`}
        style={{ paddingTop: "env(safe-area-inset-top)" }}
      >
        <WindowBar />
        <View class="flex-row items-center gap-3 px-3 md:px-5" style={edge()}>
          <HudButton icon="arrowLeft" label="Close player" keys="escape" hintSide="bottom" onPress={close} />
          <View class="flex-1">
            <Text role="header" class="truncate text-base font-semibold text-white">
              {request.title}
            </Text>
            <If when={request.subtitle}>
              {(line) => <Text class="truncate text-sm text-white/75">{line()}</Text>}
            </If>
          </View>
          <HudButton
            icon="info"
            label={infoShown() ? "Hide stream info" : "Stream info"}
            keys="i"
            hintSide="bottom"
            onPress={toggleInfo}
          />
        </View>
      </View>

      <If when={infoShown() ? playback.plan() : null}>
        {(plan) => (
          <View class="pointer-events-none absolute inset-x-0 px-3 md:px-5" style={{ top: 108 * scale(), ...edge() }}>
            <InfoPanel plan={plan()} playback={playback} size={size()} stalls={stalls()} />
          </View>
        )}
      </If>

      <If when={playback.status() !== "error"}>
        <View
          testID="player-controls"
          class={`absolute inset-x-0 bottom-0 gap-1 bg-linear-to-t from-black/85 to-transparent px-3 pt-12 transition-opacity duration-200 md:px-5 ${shown() ? "opacity-100" : "pointer-events-none opacity-0"}`}
          style={
            isTv()
              ? { ...edge(), paddingBottom: 24 * scale() }
              : { paddingBottom: "calc(env(safe-area-inset-bottom) + 12px)" }
          }
        >
          <If when={playback.message()}>
            {(text) => (
              <View role="status" class="mb-2 self-center rounded-md bg-black/80 px-3 py-2">
                <Text class="text-center text-sm text-white">{text()}</Text>
              </View>
            )}
          </If>
          <If when={currentChapter()}>
            {(chapter) => (
              <Text testID="player-chapter" class="truncate px-2 text-sm text-white/75">
                {chapter().name}
              </Text>
            )}
          </If>
          <View class="flex-row items-center gap-3 px-2">
            <Text testID="player-position" class="min-w-12 text-sm tabular-nums text-white">
              {clock(positionMs())}
            </Text>
            <View
              class="flex-1 justify-center"
              onLayout={({ bounds }) => timelineWidth.set(bounds.size.width)}
              onMouseMove={({ position }) => hoverX.set(position.x)}
              onMouseLeave={() => hoverX.set(null)}
            >
              <If when={previewMs() !== null && playback.status() === "ready"}>
                <SeekPreview
                  ms={previewMs() ?? 0}
                  left={((previewMs() ?? 0) / Math.max(1, playback.durationMs())) * timelineWidth()}
                  width={timelineWidth()}
                  chapter={previewChapter()}
                  trickplay={playback.trickplay()}
                  sheetUrl={playback.previewSheet}
                />
              </If>
              <Slider
                testID="seek-bar"
                accessibilityLabel="Position"
                value={positionMs()}
                max={Math.max(1, playback.durationMs())}
                step={1000}
                disabled={playback.status() !== "ready"}
                onChange={({ value }) => {
                  cancelUpNextCountdown();
                  wake();
                  scrub.set(value as number);
                }}
                onChangeEnd={({ value }) =>
                  batch(() => {
                    cancelUpNextCountdown();
                    playback.seek(value as number);
                    scrub.set(null);
                  })
                }
                trackClass="group h-11 justify-center pointer-fine:h-6"
                indicatorClass="h-1 rounded-full bg-white/30 group-hover:h-1.5"
                rangeClass="rounded-full bg-primary"
                thumbClass={`size-4 rounded-full bg-white pointer-fine:size-3.5 ${focusRing}`}
              />
              <Each of={chapterMarkers()}>
                {(chapter) => (
                  <View
                    class="pointer-events-none absolute h-2 w-0.5 rounded-full bg-white/80"
                    style={{ left: `${(chapter().startMs / Math.max(1, playback.durationMs())) * 100}%` }}
                  />
                )}
              </Each>
            </View>
            <Text class="min-w-12 text-right text-sm tabular-nums text-white/75">{clock(playback.durationMs())}</Text>
          </View>
          <View class="flex-row items-center">
            <View class="flex-1 flex-row items-center gap-1">
              <If when={platform.desktop && !isCompact() && !isTv()}>
                <HudButton
                  icon={muted() || volume() === 0 ? "volumeOff" : "volume"}
                  label={muted() || volume() === 0 ? "Unmute" : "Mute"}
                  keys="m"
                  onPress={() => {
                    wake();
                    if (muted() || volume() === 0) {
                      muted.set(false);
                      if (volume() === 0) volume.set(0.5);
                    } else {
                      muted.set(true);
                    }
                  }}
                />
                <View class="w-24 justify-center px-1">
                  <Slider
                    testID="volume-bar"
                    accessibilityLabel="Volume"
                    value={muted() ? 0 : Math.round(volume() * 100)}
                    max={100}
                    step={5}
                    onChange={({ value }) => {
                      wake();
                      const next = Math.max(0, Math.min(100, value as number)) / 100;
                      batch(() => {
                        volume.set(next);
                        if (next > 0 && muted()) muted.set(false);
                      });
                    }}
                    trackClass="group h-6 justify-center"
                    indicatorClass="h-1 rounded-full bg-white/30 group-hover:h-1.5"
                    rangeClass="rounded-full bg-white"
                    thumbClass={`size-3 rounded-full bg-white ${focusRing}`}
                  />
                </View>
              </If>
              <If when={playback.chapters().length > 0}>
                <TrackMenu
                  icon="chapters"
                  label="Chapters"
                  align="start"
                  options={chapterOptions()}
                  value={currentChapterIndex()}
                  onChange={(index) => playback.seek(playback.chapters()[index]!.startMs)}
                  onOpenChange={menuChange}
                />
              </If>
            </View>
            <If when={prevEpisode()}>
              {(ep) => (
                <HudButton
                  testID="player-prev-episode"
                  icon="chevronLeft"
                  label={`Previous: ${ep().title}`}
                  keys="shift+p"
                  onPress={() => goToEpisode(ep())}
                />
              )}
            </If>
            <HudButton
              icon="skipBack"
              label="Back 10 seconds"
              keys="left"
              onPress={() => {
                cancelUpNextCountdown();
                playback.skip(-SKIP_MS);
              }}
            />
            <HudButton
              large
              testID="player-toggle"
              icon={playback.paused() ? "play" : "pause"}
              label={playback.paused() ? "Play" : "Pause"}
              keys="space"
              onPress={() => {
                cancelUpNextCountdown();
                playback.togglePaused();
              }}
            />
            <HudButton
              icon="skipForward"
              label="Forward 10 seconds"
              keys="right"
              onPress={() => {
                cancelUpNextCountdown();
                playback.skip(SKIP_MS);
              }}
            />
            <If when={nextEpisode()}>
              {(ep) => (
                <HudButton
                  testID="player-next-episode"
                  icon="chevronRight"
                  label={`Next: ${ep().title}`}
                  keys="shift+n"
                  onPress={() => goToEpisode(ep())}
                />
              )}
            </If>
            <View class="flex-1 flex-row justify-end">
              <If when={audioTracks().length > 0}>
                <TrackMenu
                  icon="audioLines"
                  label="Audio"
                  options={audioOptions()}
                  value={playback.audio() ?? audioTracks()[0]!.index}
                  onChange={playback.setAudio}
                  onOpenChange={menuChange}
                />
              </If>
              <If when={subtitleTracks().length > 0}>
                <TrackMenu
                  icon="captions"
                  label="Subtitles"
                  options={subtitleOptions()}
                  value={playback.subtitle() ?? NO_SUBTITLES}
                  onChange={(index) => playback.setSubtitle(index === NO_SUBTITLES ? null : index)}
                  onOpenChange={menuChange}
                />
              </If>
              <TrackMenu
                icon="settings"
                label="Quality"
                options={qualityOptions()}
                value={playback.quality()}
                onChange={playback.setQuality}
                onOpenChange={menuChange}
              />
              <If when={window && !isCompact() && !isTv()}>
                <HudButton
                  icon={fullScreen() ? "minimize" : "maximize"}
                  label={fullScreen() ? "Exit full screen" : "Full screen"}
                  keys="f"
                  onPress={toggleFullScreen}
                />
              </If>
            </View>
          </View>
        </View>
      </If>

      {/* Always clear of the controls: one that moved when they appear would slip away from the pointer. */}
      <If when={!upNextVisible() && playback.status() === "ready" ? playback.segment() : undefined}>
        {(segment) => (
          <View
            class="absolute right-4 md:right-7"
            style={{ bottom: 190 * scale(), ...(isTv() && { right: pageInset() }) }}
          >
            <Press
              testID="skip-segment"
              onPress={skipSegment}
              style={isTv() ? { height: 44 * scale(), paddingHorizontal: 20 * scale() } : undefined}
              class={`h-11 flex-row items-center justify-center gap-2 rounded-md bg-white px-5 shadow-lg transition duration-150 hover:bg-white/90 active:scale-[0.97] motion-reduce:active:scale-100 ${focusRing}`}
            >
              <Text class="text-sm font-semibold text-black">{skipLabel[segment().kind]}</Text>
              <Icon name="chevronRight" class="tint-black" />
            </Press>
          </View>
        )}
      </If>

      <If when={upNextVisible() ? nextEpisode() : null}>
        {(next) => (
          <View
            testID="up-next-card"
            class="absolute right-4 w-[320px] gap-3 rounded-lg border border-border-strong bg-card/95 p-4 shadow-lg md:right-7"
            style={{ bottom: 190 * scale(), ...(isTv() && { right: pageInset() }) }}
          >
            <View class="flex-row items-center gap-3">
              <Artwork
                url={next().wideUrl ?? next().posterUrl}
                art={next().art}
                class="h-14 w-24 shrink-0 rounded-sm"
              />
              <View class="min-w-0 flex-1 gap-0.5">
                <Text class="text-xs font-semibold text-primary">
                  {countdown() !== null ? `Up Next in ${countdown()}s` : "Up Next"}
                </Text>
                <Text class="truncate text-sm font-semibold text-foreground-strong">{next().title}</Text>
                <If when={episodeCode(next())}>
                  {(code) => <Text class="text-xs text-muted-foreground">{code()}</Text>}
                </If>
              </View>
            </View>
            <View class="flex-row gap-2">
              <Button variant="primary" icon="play" label="Play Now" onPress={() => goToEpisode(next())} class="flex-1" />
              <Button variant="ghost" label="Cancel" onPress={dismissUpNext} />
            </View>
          </View>
        )}
      </If>
    </View>
  );
}
