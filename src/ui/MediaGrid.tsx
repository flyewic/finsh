import { type JSX, List, signal, View, windowSize } from "nsh";
import type { Pager } from "../data/pager";
import { openItem } from "../store";
import { cardGap, gridColumns, pageInset, railCardWidth } from "../theme";
import { PosterCard } from "./Cards";
import { ErrorState, LoadingState, SkeletonRow, Spinner } from "./Status";

/** A virtualized grid of poster cards that fits its columns to its width and loads pages as it scrolls. */
export function MediaGrid(props: { pager: Pager; empty: JSX.Element; testID?: string }) {
  const width = signal(windowSize().width);
  return (
    <If when={!props.pager.starting()} else={
        <LoadingState label="Loading items">
          <SkeletonRow width={railCardWidth("poster")} height={railCardWidth("poster") * 1.5} />
          <SkeletonRow width={railCardWidth("poster")} height={railCardWidth("poster") * 1.5} />
        </LoadingState>
      }>
      <List
        testID={props.testID}
        each={props.pager.items()}
        keyExtractor={(item) => item.id}
        numColumns={gridColumns(width())}
        estimatedItemSize={280}
        onLoadMore={props.pager.loadMore}
        onLayout={({ bounds }) => width.set(bounds.size.width)}
        style={{ flex: 1 }}
        contentStyle={{ paddingHorizontal: pageInset(), paddingTop: 4, paddingBottom: 32, rowGap: 24, columnGap: cardGap() }}
        empty={
          <If when={!props.pager.error()}>{props.empty}</If>
        }
        footer={
          <If
            when={props.pager.error()}
            else={
              <If when={props.pager.loading()}>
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
        {(item) => <PosterCard item={item()} onPress={() => openItem(item())} />}
      </List>
    </If>
  );
}
