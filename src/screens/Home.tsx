import { computed, Text, View } from "nsh";
import { artFor } from "../data/bridge";
import { libraryIcon, useLibraries } from "../shell/sections";
import { Hub, openItem, openLibrary } from "../store";
import { isCompact, isTv, scale } from "../layout";
import { pageInset, railCardWidth } from "../theme";
import type { LibraryView, MediaItem } from "../types";
import { Artwork } from "../ui/Artwork";
import { focusLift, focusRing } from "../ui/Button";
import { PosterCard, WatchCard } from "../ui/Cards";
import { Icon } from "../ui/Icon";
import { AccountButton } from "../shell/AccountButton";
import { Empty, Page } from "../ui/Page";
import { Rail } from "../ui/Rail";
import { ErrorState, LoadingState, SkeletonRow } from "../ui/Status";
import { Press } from "../ui/Press";

/** A way into a library, with its newest item as the picture. */
function LibraryCard(props: { library: LibraryView; newest?: MediaItem }) {
  return (
    <Press
      onPress={() => openLibrary(props.library.id)}
      class={`group rounded-lg transition-transform duration-150 active:scale-[0.97] motion-reduce:active:scale-100 ${focusRing} ${isTv() ? focusLift : ""}`}
    >
      <Artwork
        art={props.newest?.art ?? artFor(props.library.id)}
        url={props.newest?.wideUrl ?? props.newest?.posterUrl}
        class="rounded-lg border border-white/10 group-hover:border-white/40"
        style={{ height: 80 * scale() }}
      >
        <View class="flex-1 flex-row items-end gap-2 bg-black/55 p-3 transition-colors duration-150 group-hover:bg-black/35">
          <Icon name={libraryIcon[props.library.kind]} class="tint-white" />
          <Text class="min-w-0 flex-1 truncate text-sm font-semibold text-white">{props.library.name}</Text>
        </View>
      </Artwork>
    </Press>
  );
}

function WatchRail(props: { title: string; items: MediaItem[] }) {
  return (
    <If when={props.items.length > 0}>
      <Rail title={props.title} items={props.items} shape="wide">
        {(item) => <WatchCard item={item()} onPress={() => openItem(item())} />}
      </Rail>
    </If>
  );
}

function LatestRail(props: { library: LibraryView; items: MediaItem[] }) {
  return (
    <If when={props.items.length > 0}>
      <Rail
        title={`Recently Added in ${props.library.name}`}
        items={props.items}
        shape={props.library.kind === "music" ? "square" : "poster"}
        onOpen={() => openLibrary(props.library.id)}
      >
        {(item) => <PosterCard item={item()} onPress={() => openItem(item())} />}
      </Rail>
    </If>
  );
}

/** What's on the server at a glance: its libraries, what to go on with, and what's new. */
export function Home() {
  const hub = Hub()!;
  const libraries = useLibraries();
  const latest = computed(() => (hub()?.latest ?? []).filter(({ library }) => library.kind !== "live_tv"));
  const newestByLibrary = computed(() => {
    const map = new Map<string, MediaItem>();
    for (const row of latest()) {
      const first = row.items[0];
      if (first) map.set(row.library.id, first);
    }
    return map;
  });
  const newest = (id: string) => newestByLibrary().get(id);

  return (
    <Page testID="home" title={isCompact() ? "Home" : undefined} corner={<AccountButton size={32} class="size-11" />}>
      <If
        when={hub()}
        else={
          <If when={hub.error()} else={
              <LoadingState label="Loading Home">
                <SkeletonRow title width={railCardWidth("library")} height={80 * scale()} />
                <SkeletonRow title width={railCardWidth("wide")} height={railCardWidth("wide") * 0.5625} />
                <SkeletonRow title width={railCardWidth("poster")} height={railCardWidth("poster") * 1.5} />
              </LoadingState>
            }>
            <ErrorState title="Couldn't load Home" error={hub.error()} onRetry={hub.refetch} />
          </If>
        }
      >
        <View class="pb-10 pt-1" style={{ gap: 24 * scale() }}>
          <If
            when={libraries().length > 0}
            else={<Empty title="No libraries" hint="This account can't see any libraries on the server." />}
          >
            <Rail title="My Media" items={libraries()} shape="library">
              {(library) => <LibraryCard library={library()} newest={newest(library().id)} />}
            </Rail>
          </If>
          <WatchRail title="Continue Watching" items={hub()?.continueWatching ?? []} />
          <WatchRail title="Next Up" items={hub()?.nextUp ?? []} />
          <Each of={latest()} key={({ library }) => library.id}>
            {(row) => <LatestRail library={row().library} items={row().items} />}
          </Each>
        </View>
      </If>
    </Page>
  );
}
