import { computed, type JSX, linkedSignal, platform, Scroll, type ScrollRef, signal, Text, untracked, View } from "nsh";
import { isTv, scale } from "../layout";
import { cardGap, type CardShape, pageInset, railCardWidth } from "../theme";
import { focusRing, IconButton } from "./Button";
import { Icon } from "./Icon";
import { Press } from "./Press";

function RailTitle(props: { title: string }) {
  return (
    <Text role="header" class="text-base font-semibold text-foreground-strong">
      {props.title}
    </Text>
  );
}

const INITIAL_RENDER_LIMIT = 10;
const RENDER_STEP = 12;

/** A titled row of cards that scrolls sideways. A mouse also gets paging buttons. */
export function Rail<T extends { id: string }>(props: {
  title: string;
  items: T[];
  shape: CardShape | "library";
  /** Initial number of mounted cards; more mount as the rail scrolls right. */
  limit?: number;
  /** Opens everything the row samples. The title becomes a link. */
  onOpen?: () => void;
  children: (item: () => T) => JSX.Element;
}) {
  let scroll: ScrollRef | undefined;
  let offset = 0;
  const scrolledRight = signal(false);
  const atEnd = signal(false);
  const viewport = signal(0);
  const content = signal(0);
  const renderLimit = linkedSignal(() => {
    void props.items;
    return props.limit ?? INITIAL_RENDER_LIMIT;
  });
  const visibleItems = computed(() => props.items.slice(0, renderLimit()));
  const hasMore = () => renderLimit() < props.items.length;
  /** Room for the focus ring, and on a TV for the card that grows, which the row would cut off. */
  const bleed = () => (isTv() ? 14 * scale() : 4);
  const end = () => Math.max(0, content() - viewport());
  const canBack = () => scrolledRight();
  const canForward = () => !atEnd() || hasMore();
  const syncButtons = () => {
    if (!platform.desktop || isTv()) return;
    const nextBack = offset > 1;
    const nextAtEnd = offset >= end() - 1;
    if (untracked(scrolledRight) !== nextBack) scrolledRight.set(nextBack);
    if (untracked(atEnd) !== nextAtEnd) atEnd.set(nextAtEnd);
  };
  const maybeGrow = (x: number) => {
    const view = viewport();
    const total = content();
    if (view > 0 && total > 0 && renderLimit() < props.items.length && x + view >= total - view) {
      renderLimit.update((n) => Math.min(props.items.length, n + RENDER_STEP));
    }
  };
  const page = (direction: 1 | -1) => {
    const target = Math.min(end(), Math.max(0, offset + direction * viewport() * 0.8));
    if (direction > 0) maybeGrow(target);
    scroll?.scrollTo({ x: target, animated: true });
  };

  return (
    <View role="group" accessibilityLabel={props.title} class="gap-3">
      <View class="min-h-8 flex-row items-center justify-between" style={{ paddingHorizontal: pageInset() }}>
        <If when={props.onOpen} else={<RailTitle title={props.title} />}>
          <Press
            accessibilityLabel={`Open ${props.title}`}
            onPress={() => props.onOpen?.()}
            hitSlop={8}
            class={`group flex-row items-center gap-1 rounded-sm ${focusRing}`}
          >
            <RailTitle title={props.title} />
            <Icon name="chevronRight" class="transition-transform duration-150 group-hover:translate-x-0.5 group-hover:tint-foreground-strong" />
          </Press>
        </If>
        <If when={platform.desktop && !isTv() && (end() > 1 || hasMore())}>
          <View class="flex-row gap-1">
            <IconButton
              icon="chevronLeft"
              label={`Scroll ${props.title} back`}
              disabled={!canBack()}
              onPress={() => page(-1)}
            />
            <IconButton
              icon="chevronRight"
              label={`Scroll ${props.title} forward`}
              disabled={!canForward()}
              onPress={() => page(1)}
            />
          </View>
        </If>
      </View>
      <Scroll
        ref={(node) => (scroll = node)}
        horizontal
        bounces={!platform.desktop}
        scrollbar={false}
        style={{ marginVertical: 4 - bleed() }}
        onLayout={({ bounds }) => {
          viewport.set(bounds.size.width);
          if (content() > 0 && content() <= bounds.size.width) maybeGrow(offset);
          syncButtons();
        }}
        onScroll={(e) => {
          offset = e.offset.x;
          maybeGrow(offset);
          syncButtons();
        }}
      >
        <View
          class="flex-row"
          style={{ paddingHorizontal: pageInset(), paddingVertical: bleed(), gap: cardGap() }}
          onLayout={({ bounds }) => {
            content.set(bounds.size.width);
            if (viewport() > 0 && bounds.size.width <= viewport()) maybeGrow(offset);
            syncButtons();
          }}
        >
          <Each of={visibleItems()} key={(item) => item.id}>
            {(item) => <View style={{ width: railCardWidth(props.shape) }}>{props.children(item)}</View>}
          </Each>
        </View>
      </Scroll>
    </View>
  );
}
