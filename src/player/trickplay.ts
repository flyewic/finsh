// Where in the server's preview sheets the picture for a moment is.
import type { Trickplay } from "../types";

export interface Thumb {
  /** Which sheet of thumbnails it's on. */
  sheet: number;
  column: number;
  row: number;
}

export function thumbAt(trickplay: Trickplay, ms: number): Thumb | undefined {
  const { columns, rows, count, intervalMs } = trickplay;
  if (!(columns > 0 && rows > 0 && count > 0 && intervalMs > 0)) return undefined;
  const index = Math.max(0, Math.min(count - 1, Math.floor(ms / intervalMs)));
  const inSheet = index % (columns * rows);
  return {
    sheet: Math.floor(index / (columns * rows)),
    column: inSheet % columns,
    row: Math.floor(inSheet / columns),
  };
}
