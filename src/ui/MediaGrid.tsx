import { type JSX, List, signal, windowSize } from "nsh";
import { openItem } from "../store";
import { GRID_GAP, gridColumns, pageInset } from "../theme";
import type { MediaItem } from "../types";
import { PosterCard } from "./Cards";

/** A virtualized grid of poster cards that fits its columns to its width. */
export function MediaGrid(props: { items: MediaItem[]; empty: JSX.Element; testID?: string }) {
  const width = signal(windowSize().width);
  return (
    <List
      testID={props.testID}
      each={props.items}
      keyExtractor={(item) => item.id}
      numColumns={gridColumns(width())}
      estimatedItemSize={280}
      onLayout={({ bounds }) => width.set(bounds.size.width)}
      style={{ flex: 1 }}
      contentStyle={{ paddingHorizontal: pageInset(), paddingTop: 4, paddingBottom: 32, rowGap: 24, columnGap: GRID_GAP }}
      empty={props.empty}
    >
      {(item) => <PosterCard item={item()} onPress={() => openItem(item())} />}
    </List>
  );
}
