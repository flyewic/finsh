import { Text, Video, View } from "nsh";
import { clock, percent } from "../format";
import { layout } from "../layout";
import {
  currentTrack,
  hasNextTrack,
  hasPrevTrack,
  musicDurationMs,
  musicError,
  musicPaused,
  musicPlayKey,
  musicPositionMs,
  musicStreamUrl,
  nextTrack,
  onMusicError,
  onMusicLoad,
  onMusicProgress,
  prevTrack,
  stopMusic,
  toggleMusicPaused,
} from "../player/music";
import { Artwork } from "../ui/Artwork";
import { IconButton } from "../ui/Button";
import { ProgressBar } from "../ui/ProgressBar";

/** Persistent bottom bar that keeps music playing while you browse the app. */
export function MiniPlayer() {
  return (
    <If when={currentTrack()}>
      {(track) => (
        <View
          testID="mini-player"
          class="border-t border-border-strong bg-card px-4 py-2"
          style={{ paddingBottom: layout() === "phone" ? undefined : "calc(env(safe-area-inset-bottom) + 8px)" }}
        >
          <If when={musicStreamUrl()}>
            {(src) => (
              <Each of={[musicPlayKey()]}>
                {() => (
                  <Video
                    src={src()}
                    paused={musicPaused()}
                    class="pointer-events-none absolute size-0 opacity-0"
                    onLoad={({ duration }) => onMusicLoad(duration)}
                    onProgress={({ currentTime }) => onMusicProgress(currentTime)}
                    onError={({ message }) => onMusicError(message)}
                    onEnd={nextTrack}
                  />
                )}
              </Each>
            )}
          </If>
          <View class="flex-row items-center gap-3">
            <Artwork
              url={track().posterUrl}
              art={track().art}
              class="size-10 shrink-0 rounded-sm border border-border-strong"
            />
            <View class="min-w-0 flex-1 gap-1">
              <View class="flex-row items-baseline gap-2">
                <Text class="truncate text-sm font-semibold text-foreground-strong">{track().title}</Text>
                <If when={track().subtitle}>
                  {(sub) => <Text class="truncate text-xs text-muted-foreground">{sub()}</Text>}
                </If>
              </View>
              <If
                when={musicError()}
                else={
                  <View class="flex-row items-center gap-2">
                    <View class="flex-1">
                      <ProgressBar value={percent(musicPositionMs(), musicDurationMs())} label="Track progress" />
                    </View>
                    <Text class="text-xs tabular-nums text-muted-foreground">
                      {clock(musicPositionMs())} / {clock(musicDurationMs())}
                    </Text>
                  </View>
                }
              >
                {(err) => <Text class="truncate text-xs text-destructive">{err()}</Text>}
              </If>
            </View>
            <View class="flex-row items-center gap-1">
              <If when={hasPrevTrack()}>
                <IconButton icon="chevronLeft" label="Previous track" onPress={prevTrack} />
              </If>
              <IconButton
                icon={musicPaused() ? "play" : "pause"}
                label={musicPaused() ? "Play" : "Pause"}
                onPress={toggleMusicPaused}
              />
              <If when={hasNextTrack()}>
                <IconButton icon="chevronRight" label="Next track" onPress={nextTrack} />
              </If>
              <IconButton icon="close" label="Stop music" onPress={stopMusic} />
            </View>
          </View>
        </View>
      )}
    </If>
  );
}
