// Layout numbers the screens compute with. Colors and radii are tokens in theme.json.
import { isTv, type Layout, layout, scale } from "./layout";
import theme from "./theme.json";
import { platform } from "nsh";

export const SIDEBAR_WIDTH = 216;
export const NAV_RAIL_WIDTH = 84;
export const TITLE_BAR_HEIGHT = 44;

export type CardShape = "poster" | "wide" | "square" | "person";
export const ASPECT: Record<CardShape, number> = { poster: 2 / 3, wide: 16 / 9, square: 1, person: 1 };

interface Metrics {
  inset: number;
  gap: number;
  /** A card's width in a rail. Its height follows from the aspect ratio. */
  rail: Record<CardShape | "library", number>;
  /** The card width a grid aims for. */
  grid: number;
}

const metrics: Record<Layout, Metrics> = {
  phone: { inset: 16, gap: 12, rail: { library: 148, wide: 236, poster: 124, square: 124, person: 104 }, grid: 100 },
  tablet: { inset: 24, gap: 16, rail: { library: 180, wide: 272, poster: 148, square: 148, person: 112 }, grid: 140 },
  desktop: { inset: 32, gap: 16, rail: { library: 200, wide: 288, poster: 156, square: 156, person: 112 }, grid: 156 },
  tv: { inset: 48, gap: 20, rail: { library: 188, wide: 264, poster: 148, square: 148, person: 112 }, grid: 148 },
};

/** Horizontal page inset. On a TV it also keeps clear of the edges some sets cut off. */
export const pageInset = () => metrics[layout()].inset * scale();
export const cardGap = () => metrics[layout()].gap * scale();
export const railCardWidth = (shape: CardShape | "library") => metrics[layout()].rail[shape] * scale();

/** Grid columns that keep cards near their rail width. */
export function gridColumns(width: number): number {
  const usable = width - pageInset() * 2;
  return Math.max(2, Math.floor((usable + cardGap()) / (metrics[layout()].grid * scale() + cardGap())));
}

const TEXT = { xs: [12, 16], sm: [14, 20], base: [16, 24], lg: [18, 28], "2xl": [24, 32], "3xl": [30, 36], "4xl": [36, 40] };

/** The theme with text sized for a TV's distance. Nothing to change elsewhere. */
export function tvTheme() {
  if (!isTv()) return null;
  const by = scale();
  const sizes: Record<string, string> = {};
  for (const [name, [size, line]] of Object.entries(TEXT)) {
    sizes[`text-${name}`] = `${Math.round(size! * by)}px`;
    sizes[`text-${name}--line-height`] = `${Math.round(line! * by)}px`;
  }
  return { cssVars: { theme: { ...theme.cssVars.theme, ...sizes } } };
}

/** How far pages start below the window's top edge: they scroll behind the title bar. A TV's has its own row. */
export const barInset = () => (platform.desktop && !isTv() ? TITLE_BAR_HEIGHT : 0);
