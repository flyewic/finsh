import { cleanup, effect, type JSX, keymap, linkedSignal, Overlay, platform, Scroll, signal, Text, untracked, View, type ViewRef, windowSize } from "nsh";
import { Select as BaseSelect } from "nsh/base";
import { type Box, useFocusStop, usePopup } from "../focus";
import { isTv, scale } from "../layout";
import { Floating, drawsPopups } from "./Floating";
import { useHint } from "./Hint";
import { Press } from "./Press";
import type { Edge, Side } from "./place";

interface Item {
  value: string;
  title: string;
}

interface Props {
  label: string;
  items: Item[];
  value: string;
  onChange: (value: string) => void;
  onOpenChange?: (open: boolean) => void;
  side?: Side;
  align?: Edge;
  gap?: number;
  minWidth?: number;
  /** Says what it is while the mouse rests on it, for a trigger without text. */
  hint?: boolean;
  triggerClass: string;
  children: JSX.Element;
}

const listLook = "rounded-lg border border-border-strong bg-popover p-1 shadow-lg";
const rowLook = "cursor-pointer justify-center rounded-sm px-3";
/** A finger's row, a mouse's, or one with room for a TV's text. */
const rowHeight = () => (isTv() ? 36 * scale() : platform.desktop ? 32 : 44);
const MAX_ROWS = 10;
const PADDING_AND_BORDER = 10;
const MIN_WIDTH = 160;

function Choices(props: { list: Props; anchor: Box; close: () => void }) {
  const items = () => props.list.items;
  const at = linkedSignal(() => {
    const list = items();
    return Math.max(0, list.findIndex((item) => item.value === props.list.value));
  });
  const rows: ViewRef[] = [];
  let revealTimer: ReturnType<typeof setTimeout> | undefined;
  effect(() => {
    const len = items().length;
    if (rows.length > len) rows.length = len;
  });
  const choose = (index: number) => {
    const item = items()[index];
    props.close();
    if (item && item.value !== props.list.value) props.list.onChange(item.value);
  };
  const go = (index: number) => {
    const len = items().length;
    if (len === 0) return;
    at.set(Math.max(0, Math.min(len - 1, index)));
    rows[at()]?.reveal({ vertical: "nearest" });
  };
  const unbind = [
    keymap.bind(
      { up: () => go(at() - 1), down: () => go(at() + 1), home: () => go(0), end: () => go(items().length - 1) },
      { when: "always", repeat: true, overFocused: true },
    ),
    keymap.bind(
      { enter: () => choose(at()), space: () => choose(at()), tab: props.close, left: () => {}, right: () => {} },
      { when: "always", overFocused: true },
    ),
  ];
  cleanup(() => {
    clearTimeout(revealTimer);
    unbind.forEach((remove) => remove());
  });
  // The button it belongs to moves with the window's size.
  const opened = untracked(windowSize);
  effect(() => {
    const now = windowSize();
    if (now.width !== opened.width || now.height !== opened.height) untracked(props.close);
  });
  return (
    <Overlay class="absolute inset-0" onCancel={props.close}>
      <View class="absolute inset-0" onPress={props.close} />
      <Floating
        anchor={props.anchor}
        side={props.list.side ?? "bottom"}
        align={props.list.align ?? "start"}
        gap={props.list.gap ?? 4}
        minWidth={Math.max(props.anchor.width, props.list.minWidth ?? MIN_WIDTH)}
        height={Math.min(items().length, MAX_ROWS) * rowHeight() + PADDING_AND_BORDER}
        class={listLook}
      >
        <Scroll class="flex-1" role="listbox" accessibilityLabel={props.list.label}>
          <Each of={items()} key={(item) => item.value}>
            {(item, index) => (
              <View
                role="option"
                accessibilityLabel={item().title}
                accessibilityState={{ selected: item().value === props.list.value }}
                ref={(node) => {
                  rows[index()] = node;
                  if (index() === untracked(at)) {
                    clearTimeout(revealTimer);
                    revealTimer = setTimeout(() => node.reveal({ vertical: "center" }), 0);
                  }
                }}
                onMouseEnter={() => at.set(index())}
                onPress={() => choose(index())}
                class={`${rowLook} ${at() === index() ? "bg-border-strong" : ""}`}
                style={{ height: rowHeight() }}
              >
                <Text
                  class={`truncate text-sm ${item().value === props.list.value ? "text-primary" : "text-foreground"}`}
                >
                  {item().title}
                </Text>
              </View>
            )}
          </Each>
        </Scroll>
      </Floating>
    </Overlay>
  );
}

function OwnDropdown(props: Props) {
  const popup = usePopup();
  const anchor = signal<Box | null>(null);
  let node: ViewRef | undefined;
  let disposed = false;
  let opening = false;
  const close = () => {
    if (!untracked(anchor)) return;
    anchor.set(null);
    popup(false);
    props.onOpenChange?.(false);
  };
  cleanup(() => {
    disposed = true;
    close();
  });
  const open = async () => {
    if (opening || untracked(anchor) || disposed) return;
    opening = true;
    try {
      const found = await node?.measure();
      if (!found || disposed) return;
      anchor.set({ ...found.pagePosition, ...found.bounds.size });
      popup(true);
      props.onOpenChange?.(true);
    } finally {
      opening = false;
    }
  };
  return (
    <View
      ref={(view) => {
        node = view;
      }}
    >
      <Press
        accessibilityLabel={props.label}
        hint={props.hint ? props.label : undefined}
        onPress={() => void open()}
        class={props.triggerClass}
      >
        {props.children}
      </Press>
      <If when={anchor()}>{(box) => <Choices list={props} anchor={box()} close={close} />}</If>
    </View>
  );
}

function SystemDropdown(props: Props) {
  const popup = usePopup();
  const hint = useHint(() => (props.hint ? { text: props.label } : undefined));
  return (
    <BaseSelect
      accessibilityLabel={props.label}
      items={props.items}
      value={props.value}
      onChange={({ value }) => value !== null && props.onChange(value)}
      onOpenChange={({ open }) => {
        popup(open);
        props.onOpenChange?.(open);
      }}
      placement={props.side ?? "bottom"}
      align={props.align ?? "start"}
      offset={props.gap ?? 4}
      cover={false}
      trigger={
        <View ref={useFocusStop()} {...hint.props()} class={`cursor-pointer ${props.triggerClass}`}>
          {props.children}
        </View>
      }
      popupClass={listLook}
      popupStyle={platform.desktop ? { minWidth: props.minWidth ?? MIN_WIDTH } : {}}
      backdropClass="bg-black/60"
      itemClass={`${rowLook} text-sm text-foreground focus:bg-border-strong selected:text-primary`}
      itemStyle={{ height: rowHeight() }}
    />
  );
}

/** A button with a list to choose from: beside it on a desktop, a sheet from the bottom on phones. */
export const Dropdown = (props: Props) => (drawsPopups ? <OwnDropdown {...props} /> : <SystemDropdown {...props} />);
