import { cleanup, keymap, Overlay, signal, Text, View, type ViewRef } from "nsh";
import { Tooltip } from "nsh/base";
import type { Box } from "../focus";
import { isTv } from "../layout";
import { drawsPopups, Floating } from "./Floating";
import type { Side } from "./place";

export interface HintText {
  text: string;
  keys?: string;
  side?: Side;
}

const DELAY_MS = 500;
const GAP = 6;
const look = "flex-row items-center gap-2 rounded-md border border-border-strong bg-popover px-2.5 py-1.5 shadow-lg";

function Words(props: { hint: HintText }) {
  return (
    <>
      <Text class="text-xs font-medium text-foreground-strong">{props.hint.text}</Text>
      <If when={props.hint.keys}>
        {(keys) => <Text class="text-xs text-muted-foreground">{keymap.label(keys())}</Text>}
      </If>
    </>
  );
}

const shown = signal<{ hint: HintText; anchor: Box } | null>(null);

/**
 * Says what a control does, and its shortcut, while the mouse rests on it.
 * Returns the props to give the control, and what to call with its ref.
 */
export function useHint(hint: () => HintText | undefined) {
  if (!drawsPopups) {
    return {
      attach: (_node: ViewRef) => {},
      hide: () => {},
      props: () => {
        const own = hint();
        if (!own) return {};
        return {
          tooltip: (
            // On a TV every move of the focus would bring one up.
            <Tooltip placement={own.side ?? "top"} offset={GAP} margin={8} disabled={isTv()} class={look}>
              <Words hint={own} />
            </Tooltip>
          ),
        };
      },
    };
  }
  let node: ViewRef | undefined;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let mine = false;
  const hide = () => {
    clearTimeout(timer);
    timer = undefined;
    if (mine) shown.set(null);
    mine = false;
  };
  const show = async () => {
    const asked = timer;
    const found = await node?.measure();
    const own = hint();
    // The mouse may have left meanwhile.
    if (!found || !own || asked === undefined || timer !== asked) return;
    mine = true;
    shown.set({ hint: own, anchor: { ...found.pagePosition, ...found.bounds.size } });
  };
  cleanup(hide);
  return {
    attach: (next: ViewRef) => {
      node = next;
    },
    hide,
    props: () => ({
      onMouseEnter: () => {
        if (!hint() || isTv()) return;
        clearTimeout(timer);
        timer = setTimeout(show, DELAY_MS);
      },
      onMouseLeave: hide,
    }),
  };
}

/** Where the hints show. Once, at the app's root. */
export function HintLayer() {
  return (
    <If when={shown()}>
      {(now) => (
        <Overlay class="pointer-events-none absolute inset-0">
          <Floating anchor={now().anchor} side={now().hint.side ?? "top"} align="center" gap={GAP} class={look}>
            <Words hint={now().hint} />
          </Floating>
        </Overlay>
      )}
    </If>
  );
}
