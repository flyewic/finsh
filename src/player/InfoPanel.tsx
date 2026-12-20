import { computed, Text, View } from "nsh";
import { clock } from "../format";
import { scale } from "../layout";
import type { PlaybackPlan } from "../types";
import type { Playback } from "./playback";
import { streamInfo } from "./streamInfo";

function Line(props: { label: string; value?: string }) {
  return (
    <If when={props.value}>
      <View class="flex-row gap-3">
        <Text class="text-xs text-white/60" style={{ width: 84 * scale() }}>
          {props.label}
        </Text>
        <Text class="min-w-0 flex-1 text-xs tabular-nums text-white">{props.value}</Text>
      </View>
    </If>
  );
}

const joined = (...parts: (string | false | undefined)[]) => parts.filter(Boolean).join(" · ");

/** What's being streamed and how, for finding out why a video behaves as it does. */
export function InfoPanel(props: {
  plan: PlaybackPlan;
  playback: Playback;
  size: { width: number; height: number } | null;
  stalls: number;
}) {
  const info = computed(() => streamInfo(props.plan));
  const audio = () => props.plan.audioTracks.find((track) => track.index === props.playback.audio());
  const subtitle = () => props.plan.subtitleTracks.find((track) => track.index === props.playback.subtitle());
  const state = () =>
    props.playback.status() !== "ready" ? "Loading" : props.playback.waiting() ? "Buffering" : props.playback.paused() ? "Paused" : "Playing";
  return (
    <View
      testID="player-info"
      accessibilityLabel="Stream information"
      class="pointer-events-none gap-1.5 rounded-lg bg-black/80 p-4"
      style={{ width: 380 * scale(), maxWidth: "100%" }}
    >
      <Line label="Playback" value={joined(info().method, info().container)} />
      <Line label="Why" value={info().reasons} />
      <Line
        label="Video"
        value={joined(props.size ? `${props.size.width} × ${props.size.height}` : undefined, info().videoCodec, info().bitrate)}
      />
      <Line
        label="Audio"
        value={joined(audio()?.title, audio()?.codec, !!info().audioCodec && `sent as ${info().audioCodec}`)}
      />
      <Line label="Subtitles" value={subtitle() ? joined(subtitle()!.title, subtitle()!.codec, props.playback.burnsIn() && "drawn by the server") : "Off"} />
      <Line
        label="State"
        value={joined(state(), `${clock(props.playback.positionMs())} of ${clock(props.playback.durationMs())}`, `${props.stalls} ${props.stalls === 1 ? "stall" : "stalls"}`)}
      />
      <Line label="Address" value={info().address} />
      <Line label="Source" value={props.plan.mediaSourceId} />
      <Line label="Session" value={props.plan.playSessionId} />
    </View>
  );
}
