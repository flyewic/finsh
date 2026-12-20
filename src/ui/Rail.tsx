import { type JSX, platform, Scroll, type ScrollRef, signal, Text, View } from "nsh";
import { type CardShape, pageInset, railCardWidth } from "../theme";
import { IconButton } from "./Button";

/** A titled row of cards that scrolls sideways. A mouse also gets paging buttons. */
export function Rail<T extends { id: string }>(props: {
  title: string;
  items: T[];
  shape: CardShape;
  children: (item: () => T) => JSX.Element;
}) {
  let scroll: ScrollRef | undefined;
  const offset = signal(0);
  const viewport = signal(0);
  const content = signal(0);
  const end = () => Math.max(0, content() - viewport());
  const page = (direction: 1 | -1) =>
    scroll?.scrollTo({ x: Math.min(end(), Math.max(0, offset() + direction * viewport() * 0.8)), animated: true });

  return (
    <View role="group" accessibilityLabel={props.title} class="gap-3">
      <View class="h-8 flex-row items-center justify-between" style={{ paddingHorizontal: pageInset() }}>
        <Text role="header" class="text-lg font-semibold text-foreground-strong">
          {props.title}
        </Text>
        <If when={platform.desktop && end() > 1}>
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
        onLayout={({ bounds }) => viewport.set(bounds.size.width)}
        onScroll={(e) => offset.set(e.offset.x)}
      >
        <View
          class="flex-row gap-4 py-1"
          style={{ paddingHorizontal: pageInset() }}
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
