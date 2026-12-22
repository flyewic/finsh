import { computed, type JSX, List, platform, signal, View, windowSize } from "nsh";
import type { Pager } from "../data/pager";
import { layout } from "../layout";
import { openItem } from "../store";
import { cardGap, gridColumns, pageInset, railCardWidth, SIDEBAR_WIDTH } from "../theme";
import { PosterCard } from "./Cards";
import { ErrorState, LoadingState, SkeletonRow, Spinner } from "./Status";

const ROW_GAP = 24;
const HEADER_GAP = 4;

/** A virtualized grid of poster cards that fits its columns to its width and loads pages as it scrolls. */
export function MediaGrid(props: { pager: Pager; header: JSX.Element; empty: JSX.Element; testID?: string }) {
  const initialWidth = () => {
    const w = windowSize().width;
    const mode = layout();
    return mode === "desktop" ? Math.max(0, w - SIDEBAR_WIDTH) : mode === "tablet" ? Math.max(0, w - 72) : w;
  };
  const width = signal(initialWidth());
  const columns = computed(() => gridColumns(width()));
  const estimatedRowHeight = computed(() => {
    const cols = Math.max(1, columns());
    const inset = pageInset();
    const gap = cardGap();
    const usable = Math.max(120, width() - inset * 2 - gap * (cols - 1));
    return Math.round((usable / cols) * 1.5 + 48);
  });
  return (
    <View class="flex-1" style={{ paddingTop: "env(safe-area-inset-top)" }}>
      <List
        testID={props.testID}
        bounces={!platform.desktop}
        each={props.pager.items()}
        keyExtractor={(item) => item.id}
        numColumns={columns()}
        estimatedItemSize={estimatedRowHeight()}
        onLoadMore={props.pager.loadMore}
        onLayout={({ bounds }) => width.set(bounds.size.width)}
        style={{ flex: 1 }}
        contentStyle={{ paddingHorizontal: pageInset(), paddingBottom: 32, rowGap: ROW_GAP, columnGap: cardGap() }}
        header={<View style={{ marginBottom: HEADER_GAP - ROW_GAP }}>{props.header}</View>}
        empty={
          <If when={props.pager.starting()} else={<If when={!props.pager.error()}>{props.empty}</If>}>
            {/* The skeletons bring the page's inset along. */}
            <View style={{ marginHorizontal: -pageInset() }}>
              <LoadingState label="Loading items">
                <SkeletonRow width={railCardWidth("poster")} height={railCardWidth("poster") * 1.5} />
                <SkeletonRow width={railCardWidth("poster")} height={railCardWidth("poster") * 1.5} />
              </LoadingState>
            </View>
          </If>
        }
        footer={
          <If
            when={props.pager.error()}
            else={
              <If when={props.pager.loading() && !props.pager.starting()}>
                <View class="h-16 items-center justify-center">
                  <Spinner />
                </View>
              </If>
            }
          >
            <ErrorState title="Couldn't load items" error={props.pager.error()} onRetry={props.pager.retry} />
          </If>
        }
      >
        {(item) => <PosterCard item={item()} hidePlay onPress={() => openItem(item())} />}
      </List>
    </View>
  );
}
