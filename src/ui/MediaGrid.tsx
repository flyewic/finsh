import { computed, Image, type JSX, List, platform, signal, untracked, View, windowSize } from "nsh";
import type { Pager } from "../data/pager";
import { layout, scale } from "../layout";
import { openItem } from "../store";
import { ASPECT, cardGap, gridColumns, pageInset, railCardWidth, SIDEBAR_WIDTH } from "../theme";
import { PosterCard } from "./Cards";
import { ErrorState, LoadingState, SkeletonRow, Spinner } from "./Status";

const ROW_GAP = 24;
const HEADER_GAP = 4;
const MAX_PREFETCHED_URLS = 512;

/** A virtualized grid of poster cards that fits its columns to its width and loads pages as it scrolls. */
export function MediaGrid(props: {
  pager: Pager;
  header: JSX.Element;
  empty: JSX.Element;
  shape?: "poster" | "square";
  testID?: string;
}) {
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
    const aspect = ASPECT[props.shape ?? "poster"];
    return Math.round(usable / cols / aspect + 48 * scale());
  });
  const each = () => props.pager.listSource?.() ?? props.pager.items();
  const prefetched = new Set<string>();
  const prefetch = ({ first, last }: { first: number; last: number }) => {
    const list = untracked(props.pager.items);
    const end = Math.min(last, list.length - 1);
    for (let i = Math.max(0, first); i <= end; i++) {
      const url = list[i]?.posterUrl;
      if (!url || prefetched.has(url)) continue;
      if (prefetched.size >= MAX_PREFETCHED_URLS) prefetched.clear();
      prefetched.add(url);
      void Image.prefetch(url).catch(() => {
        prefetched.delete(url);
      });
    }
  };
  return (
    <View class="flex-1" style={{ paddingTop: "env(safe-area-inset-top)" }}>
      <List
        testID={props.testID}
        bounces={!platform.desktop}
        each={each()}
        keyExtractor={(item) => item.id}
        numColumns={columns()}
        estimatedItemSize={estimatedRowHeight()}
        loadMoreThreshold={2.5}
        onLoadMore={props.pager.loadMore}
        onPrefetch={prefetch}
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
