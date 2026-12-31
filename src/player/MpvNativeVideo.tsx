import { nativeComponent, type NativeComponentRef } from "nsh";

interface MpvSurfaceProps {
  src: string;
  paused?: boolean;
  muted?: boolean;
  volume?: number;
  audioTrack?: number | null;
  subtitleTrack?: number | null;
}

interface MpvSurfaceEvents {
  load: { duration: number; size: { width: number; height: number } };
  resize: { width: number; height: number };
  progress: { currentTime: number };
  buffer: { isBuffering: boolean };
  end: Record<string, never>;
  error: { message: string };
}

const MpvSurface = nativeComponent<MpvSurfaceProps, MpvSurfaceEvents>("finsh/mpv", {
  props: ["src", "paused", "muted", "volume", "audioTrack", "subtitleTrack"],
  events: ["load", "resize", "progress", "buffer", "end", "error"],
});

export interface MpvNativeVideoHandle {
  seek: (seconds: number) => void;
}

export function MpvNativeVideo(props: {
  ref?: (handle: MpvNativeVideoHandle | null) => void;
  testID?: string;
  src: string;
  paused?: boolean;
  muted?: boolean;
  volume?: number;
  audioTrack?: number | null;
  subtitleTrack?: number | null;
  class?: string;
  onLoad?: (event: { duration: number; size: { width: number; height: number } }) => void;
  onResize?: (event: { width: number; height: number }) => void;
  onProgress?: (event: { currentTime: number }) => void;
  onBuffer?: (event: { isBuffering: boolean }) => void;
  onError?: (event: { message: string }) => void;
  onEnd?: () => void;
}) {
  return (
    <MpvSurface
      ref={(node: NativeComponentRef | null) => {
        props.ref?.(
          node
            ? {
                seek: (seconds: number) => {
                  node.command("seek", { seconds });
                },
              }
            : null,
        );
      }}
      testID={props.testID}
      class={props.class}
      src={props.src}
      paused={props.paused}
      muted={props.muted}
      volume={props.volume}
      audioTrack={props.audioTrack}
      subtitleTrack={props.subtitleTrack}
      onLoad={props.onLoad}
      onResize={props.onResize}
      onProgress={props.onProgress}
      onBuffer={props.onBuffer}
      onError={props.onError}
      onEnd={props.onEnd}
    />
  );
}
