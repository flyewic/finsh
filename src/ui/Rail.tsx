import { type JSX, platform, Scroll, type ScrollRef, signal, Text, View } from "nsh";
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

/** A titled row of cards that scrolls sideways. A mouse also gets paging buttons. */
export function Rail<T extends { id: string }>(props: {
  title: string;
  items: T[];
  shape: CardShape | "library";
  /** Opens everything the row samples. The title becomes a link. */
  onOpen?: () => void;
  children: (item: () => T) => JSX.Element;
}) {
  let scroll: ScrollRef | undefined;
  const offset = signal(0);
  const viewport = signal(0);
  const content = signal(0);
  /** Room for the focus ring, and on a TV for the card that grows, which the row would cut off. */
  const bleed = () => (isTv() ? 14 * scale() : 4);
  const end = () => Math.max(0, content() - viewport());
  const page = (direction: 1 | -1) =>
    scroll?.scrollTo({ x: Math.min(end(), Math.max(0, offset() + direction * viewport() * 0.8)), animated: true });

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
        <If when={platform.desktop && !isTv() && end() > 1}>
          <View class="flex-row gap-1">
            <IconButton
              icon="chevronLeft"
              label={`Scroll ${props.title} back`}
              disabled={offset() <= 1}
              onPress={() => page(-1)}
            />
            <IconButton
              icon="chevronRight"
              label={`Scroll ${props.title} forward`}
              disabled={offset() >= end() - 1}
              onPress={() => page(1)}
            />
          </View>
        </If>
      </View>
      <Scroll
        ref={(node) => (scroll = node)}
        horizontal
        scrollbar={false}
        style={{ marginVertical: 4 - bleed() }}
        onLayout={({ bounds }) => viewport.set(bounds.size.width)}
        onScroll={(e) => offset.set(e.offset.x)}
      >
        <View
          class="flex-row"
          style={{ paddingHorizontal: pageInset(), paddingVertical: bleed(), gap: cardGap() }}
          onLayout={({ bounds }) => content.set(bounds.size.width)}
        >
          <Each of={props.items} key={(item) => item.id}>
            {(item) => <View style={{ width: railCardWidth(props.shape) }}>{props.children(item)}</View>}
          </Each>
        </View>
      </Scroll>
    </View>
  );
}
