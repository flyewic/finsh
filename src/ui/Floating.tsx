import { computed, type JSX, platform, signal, View, windowSize } from "nsh";
import type { Box } from "../focus";
import { type Edge, place, type Side } from "./place";

/**
 * Linux draws lists and tooltips inside the window. NSH 0.10.1 puts its own in GTK
 * popovers, and a theme in ~/.config/gtk-4.0/gtk.css (KDE writes one there) outranks
 * the CSS that clears their frame. Its border then shows around ours, and its
 * padding makes NSH shrink a list to nothing.
 */
export const drawsPopups = platform.os === "linux";

/** A box next to `anchor`, for use in an `Overlay` that fills the window. */
export function Floating(props: {
  anchor: Box;
  side: Side;
  align: Edge;
  gap: number;
  class: string;
  minWidth?: number;
  /** For content that can scroll: how tall it wants to be. */
  height?: number;
  children: JSX.Element;
}) {
  const size = signal<{ width: number; height: number } | null>(null);
  const box = computed(() =>
    place(props.anchor, { width: size()?.width ?? 0, height: props.height ?? size()?.height ?? 0 }, windowSize(), {
      side: props.side,
      align: props.align,
      gap: props.gap,
    }),
  );
  const maxHeight = computed(() => {
    const room = windowSize().height;
    if (props.side === "left" || props.side === "right") return Math.max(0, room - 16);
    const above = props.anchor.y - props.gap - 8;
    const below = room - 8 - (props.anchor.y + props.anchor.height + props.gap);
    return Math.max(0, Math.max(above, below));
  });
  return (
    <View
      class={`absolute ${props.class}`}
      onLayout={({ bounds }) => {
        const { width, height } = bounds.size;
        const known = size();
        if (known?.width !== width || known.height !== height) size.set({ width, height });
      }}
      style={{
        left: box().x,
        top: box().y,
        minWidth: props.minWidth,
        maxWidth: Math.max(0, windowSize().width - 16),
        height: props.height === undefined ? undefined : box().height,
        maxHeight: props.height === undefined ? maxHeight() : undefined,
        // Its place depends on its size, known after the first layout.
        opacity: size() ? 1 : 0,
      }}
    >
      {props.children}
    </View>
  );
}
