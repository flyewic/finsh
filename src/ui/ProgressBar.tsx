import { Progress } from "nsh/base";

/** How far into an item the viewer is. */
export function ProgressBar(props: { value: number; label: string; class?: string }) {
  return (
    <Progress
      value={props.value}
      accessibilityLabel={props.label}
      class={props.class}
      trackClass="h-1 overflow-hidden rounded-full bg-white/25"
      indicatorClass="h-1 rounded-full bg-primary"
    />
  );
}
