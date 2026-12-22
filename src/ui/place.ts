// Where a list or a tooltip goes inside the window, next to what it belongs to.
import type { Box } from "../focus";

export type Side = "top" | "bottom" | "left" | "right";
export type Edge = "start" | "center" | "end";

const MARGIN = 8;

const clamp = (value: number, size: number, room: number) =>
  Math.max(MARGIN, Math.min(value, room - MARGIN - size));

/**
 * On `side` of `anchor`, or across from it when only there is room. `height`
 * comes back smaller when neither side has enough.
 */
export function place(
  anchor: Box,
  size: { width: number; height: number },
  room: { width: number; height: number },
  { side, align, gap }: { side: Side; align: Edge; gap: number },
): Box {
  if (side === "left" || side === "right") {
    const left = anchor.x - gap - size.width;
    const right = anchor.x + anchor.width + gap;
    const fitsLeft = left >= MARGIN;
    const fitsRight = right + size.width <= room.width - MARGIN;
    const x = side === "right" ? (fitsRight || !fitsLeft ? right : left) : fitsLeft || !fitsRight ? left : right;
    const y =
      align === "start"
        ? anchor.y
        : align === "end"
          ? anchor.y + anchor.height - size.height
          : anchor.y + (anchor.height - size.height) / 2;
    const height = Math.max(0, Math.min(size.height, room.height - MARGIN * 2));
    return { x: clamp(x, size.width, room.width), y: clamp(y, height, room.height), width: size.width, height };
  }
  const above = anchor.y - gap - MARGIN;
  const below = room.height - MARGIN - (anchor.y + anchor.height + gap);
  const [own, other] = side === "top" ? [above, below] : [below, above];
  const top = (size.height <= own || own >= other) === (side === "top");
  const height = Math.max(0, Math.min(size.height, top ? above : below));
  const x =
    align === "start"
      ? anchor.x
      : align === "end"
        ? anchor.x + anchor.width - size.width
        : anchor.x + (anchor.width - size.width) / 2;
  return {
    x: clamp(x, size.width, room.width),
    y: top ? anchor.y - gap - height : anchor.y + anchor.height + gap,
    width: size.width,
    height,
  };
}
