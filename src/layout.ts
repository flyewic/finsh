// Which of the four layouts the app wears: the one that suits the window, unless the user picked one.
import { computed, platform, signal, Storage, windowSize } from "nsh";

export type Layout = "phone" | "tablet" | "desktop" | "tv";
export type LayoutChoice = "auto" | Layout;

export const layoutChoices: { value: LayoutChoice; label: string }[] = [
  { value: "auto", label: "Automatic" },
  { value: "phone", label: "Phone" },
  { value: "tablet", label: "Tablet" },
  { value: "desktop", label: "Desktop" },
  { value: "tv", label: "TV" },
];

const KEY = "layout";
/** Below this width the other layouts' navigation leaves no room for content. */
const PHONE_WIDTH = 768;
const DESKTOP_WIDTH = 1100;
const FORCED_PHONE_WIDTH = 600;

const choice = signal<LayoutChoice>("auto");
export const layoutChoice = () => choice();

/** Reads the saved choice. The first frame doesn't wait for it. */
export async function loadLayout() {
  const saved = await Storage.getItem(KEY);
  const known = layoutChoices.find((option) => option.value === saved);
  if (known) choice.set(known.value);
}

export function chooseLayout(next: LayoutChoice) {
  choice.set(next);
  // A device that refuses to store it still switches, until the next launch.
  Storage.setItem(KEY, next).catch(() => {});
}

export const layout = computed((): Layout => {
  const { width } = windowSize();
  if (width < FORCED_PHONE_WIDTH) return "phone";
  const picked = choice();
  if (picked !== "auto") return picked;
  if (platform.idiom === "tv") return "tv";
  if (width < PHONE_WIDTH) return "phone";
  return platform.desktop && width >= DESKTOP_WIDTH ? "desktop" : "tablet";
});

export const isCompact = () => layout() === "phone";
export const isTv = () => layout() === "tv";

/** TVs differ in how many points they claim to be wide, not in how far away they are. */
const TV_BASE_WIDTH = 1120;
/** How much larger than usual things are drawn: 1 everywhere but on a TV. */
export const scale = () => (isTv() ? Math.min(3, Math.max(1, windowSize().width / TV_BASE_WIDTH)) : 1);
