// Layout numbers the screens compute with. Colors and radii are tokens in theme.json.
import { windowSize } from "nsh";

/** Below this window width the sidebar gives way to the bottom tab bar. */
export const COMPACT_WIDTH = 768;
export const isCompact = () => windowSize().width < COMPACT_WIDTH;

export const SIDEBAR_WIDTH = 216;
export const TITLE_BAR_HEIGHT = 44;

/** Horizontal page inset. */
export const pageInset = () => (isCompact() ? 16 : 32);

export type CardShape = "poster" | "wide" | "square" | "person";
export const ASPECT: Record<CardShape, number> = { poster: 2 / 3, wide: 16 / 9, square: 1, person: 1 };

/** A card's width in a rail. Its height follows from the aspect ratio. */
export function railCardWidth(shape: CardShape): number {
  if (shape === "wide") return isCompact() ? 236 : 288;
  if (shape === "person") return 112;
  return isCompact() ? 124 : 156;
}

export const GRID_GAP = 16;

/** Grid columns that keep cards near their rail width. */
export function gridColumns(width: number): number {
  const target = isCompact() ? 100 : 156;
  const usable = width - pageInset() * 2;
  return Math.max(2, Math.floor((usable + GRID_GAP) / (target + GRID_GAP)));
}
