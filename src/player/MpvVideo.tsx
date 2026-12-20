import { gpuView, signal } from "nsh";

interface MpvSeekProp {
  seq: number;
  seconds: number;
}

interface MpvProps {
  src: string;
  startSec: number;
  paused: boolean;
  muted: boolean;
  volume: number;
  seek: MpvSeekProp;
}

interface MpvEvents {
  load: { duration: number };
  progress: { currentTime: number; duration: number };
  end: Record<string, never>;
  error: { message: string };
}

const MpvSurface = gpuView<MpvProps, MpvEvents>("finsh/mpv", {
  props: ["src", "startSec", "paused", "muted", "volume", "seek"],
  events: ["load", "progress", "end", "error"],
});

export interface MpvHandle {
  seek(seconds: number): void;
}

export interface MpvVideoProps {
  testID?: string;
  src: string;
  startSec?: number;
  paused: boolean;
  muted: boolean;
  class?: string;
  onReady?: (handle: MpvHandle) => void;
  onLoad?: (event: { duration: number }) => void;
  onProgress?: (event: { currentTime: number }) => void;
  onEnd?: () => void;
  onError?: (event: { message: string }) => void;
}

/** Native `libmpv` playback surface rendered inside NSH via `nsh-gpu`. */
export function MpvVideo(props: MpvVideoProps) {
  let seq = 0;
  const seekState = signal<MpvSeekProp>({ seq: 0, seconds: 0 });
  props.onReady?.({
    seek(seconds: number) {
      seq += 1;
      seekState.set({ seq, seconds });
    },
  });

  return (
    <MpvSurface
      testID={props.testID}
      class={props.class}
      src={props.src}
      startSec={props.startSec ?? 0}
      paused={props.paused}
      muted={props.muted}
      volume={1}
      seek={seekState()}
      onLoad={(e) => props.onLoad?.(e)}
      onProgress={(e) => props.onProgress?.(e)}
      onEnd={() => props.onEnd?.()}
      onError={(e) => props.onError?.(e)}
    />
  );
}
