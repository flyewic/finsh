// Moving the keyboard focus with a TV remote's arrows: to the nearest control that way.
import { cleanup, context, effect, keymap, signal, type ViewRef } from "nsh";
import { isTv } from "./layout";

export type Direction = "up" | "down" | "left" | "right";

interface Stop {
  node: ViewRef;
  /** Part of the navigation, which is never where a new page starts. */
  nav: boolean;
  /** Where a page's focus starts, over its first control. */
  primary: boolean;
  active: () => boolean;
}
export interface Box {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** Whether a page's controls can take the focus: pages under another one stay mounted. */
export const FocusScope = context<() => boolean>(() => true);

const stops = new Set<Stop>();
let current: Stop | undefined;

/** Makes a control reachable with the arrows. Returns the `ref` to give it. */
export function useFocusStop({ nav = false, primary = false } = {}): (ref: { node: ViewRef } | ViewRef) => void {
  const active = FocusScope();
  let stop: Stop | undefined;
  cleanup(() => {
    if (stop) {
      stops.delete(stop);
      if (stop === current) current = undefined;
    }
  });
  return (ref) => {
    const wasCurrent = stop !== undefined && stop === current;
    if (stop) stops.delete(stop);
    stop = { node: "node" in ref ? ref.node : ref, nav, primary, active };
    stops.add(stop);
    if (wasCurrent) current = stop;
  };
}

const popups = signal(0);
/** For a control with a list: an open list keeps the arrows. Returns what to tell when it opens or closes. */
export function usePopup() {
  let open = false;
  const change = (next: boolean) => {
    if (next === open) return;
    open = next;
    popups.update((n) => n + (next ? 1 : -1));
  };
  cleanup(() => change(false));
  return change;
}

/**
 * Sends a remote's arrows to `move` while `active`. They come before a focused
 * control's own use of them: Down on a drop-down goes down, Return opens it.
 */
export function bindArrows(active: () => boolean, move: (direction: Direction) => void) {
  effect(() => {
    if (!isTv() || !active() || popups() > 0) return;
    const to = (direction: Direction) => () => move(direction);
    const unbind = [
      keymap.bind({ up: to("up"), down: to("down") }, { when: "always", repeat: true, overFocused: true }),
      // Text fields keep left and right for the caret.
      keymap.bind({ left: to("left"), right: to("right") }, { when: "notEditing", repeat: true, overFocused: true }),
    ];
    return () => unbind.forEach((remove) => remove());
  });
}

const overlap = (aStart: number, aSize: number, bStart: number, bSize: number) =>
  Math.min(aStart + aSize, bStart + bSize) - Math.max(aStart, bStart);

/** The index of the box to go to from `from`, or -1. Sideways stays in the row. */
export function nearest(from: Box, boxes: Box[], direction: Direction): number {
  const sideways = direction === "left" || direction === "right";
  const sign = direction === "right" || direction === "down" ? 1 : -1;
  let best = -1;
  let bestScore = Infinity;
  boxes.forEach((box, i) => {
    const ahead = sideways
      ? sign * (box.x + box.width / 2 - (from.x + from.width / 2))
      : sign * (box.y + box.height / 2 - (from.y + from.height / 2));
    if (ahead <= 1) return;
    const inRow = overlap(from.y, from.height, box.y, box.height) > 0;
    if (sideways !== inRow) return;
    const aside = sideways
      ? Math.abs(box.y - from.y)
      : Math.max(0, -overlap(from.x, from.width, box.x, box.width));
    // Rows come first: the next one wins even when its cards sit to the side.
    const score = sideways ? ahead + aside : ahead * 4 + aside;
    if (score < bestScore) {
      best = i;
      bestScore = score;
    }
  });
  return best;
}

async function measured(candidates: Stop[]) {
  const results = await Promise.allSettled(candidates.map((stop) => stop.node.measure()));
  return candidates.flatMap((stop, i) => {
    const result = results[i];
    if (!result || result.status !== "fulfilled") return [];
    const box = result.value;
    if (!box || !box.bounds.size.width) return [];
    return [{ stop, box: { ...box.pagePosition, ...box.bounds.size } }];
  });
}

function focus(stop: Stop) {
  current = stop;
  stop.node.focus();
  stop.node.reveal({ vertical: "center", horizontal: "nearest" });
}

/** Gives the arrows back to the page. */
export function releaseFocus() {
  current?.node.blur();
  current = undefined;
}

let moving = false;
/** Moves the focus. With nothing focused on this page, it goes to the page's first control. */
export async function moveFocus(direction: Direction) {
  if (moving) return;
  moving = true;
  try {
    const found = await measured([...stops].filter((stop) => stop.active()));
    const from = found.find(({ stop }) => stop === current);
    if (!from) {
      const page = found.filter(({ stop }) => !stop.nav);
      const first =
        page.find(({ stop }) => stop.primary) ??
        (page.length ? page : found).sort((a, b) => a.box.y - b.box.y || a.box.x - b.box.x)[0];
      if (first) focus(first.stop);
      return;
    }
    const others = found.filter((entry) => entry !== from);
    const next = others[nearest(from.box, others.map((entry) => entry.box), direction)];
    if (next) focus(next.stop);
  } finally {
    moving = false;
  }
}
