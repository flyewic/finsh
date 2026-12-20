import { resource, Scroll, Text, View } from "nsh";
import { cardSubtitle, cardTitle } from "../format";
import { Hub, openItem, play, source } from "../store";
import { isCompact, pageInset } from "../theme";
import type { MediaItem, MediaKind } from "../types";
import { Artwork } from "../ui/Artwork";
import { Button } from "../ui/Button";
import { PosterCard, WatchCard } from "../ui/Cards";
import { Empty } from "../ui/Page";
import { Rail } from "../ui/Rail";
import { ErrorState, LoadingState } from "../ui/Status";

function Hero(props: { item: MediaItem }) {
  // The hub's rows have no overview or genres. The hero shows without them until they arrive.
  const library = source();
  const detail = resource(
    () => props.item.id,
    (id) => library.detail(id),
  );
  const current = () => (detail()?.id === props.item.id ? detail() : undefined);
  const facts = () =>
    [
      props.item.kind === "episode" ? cardSubtitle(props.item) : props.item.year,
      current()?.officialRating,
      ...(current()?.genres ?? []),
    ].filter(Boolean);
  const playable = () => props.item.kind === "movie" || props.item.kind === "episode";

  return (
    <Artwork art={props.item.art} url={props.item.wideUrl} class="justify-end">
      <View
        class="justify-end gap-3 bg-linear-to-t from-background to-transparent pb-6"
        style={{ minHeight: isCompact() ? 400 : 440, paddingHorizontal: pageInset() }}
      >
        <Text role="header" class="max-w-[640px] text-4xl font-bold leading-tight text-white md:text-5xl md:leading-tight">
          {cardTitle(props.item)}
        </Text>
        <Text class="text-sm font-medium text-foreground">{facts().join(" · ")}</Text>
        <Text class="line-clamp-3 max-w-[560px] text-base leading-normal text-foreground">
          {current()?.overview ?? props.item.overview ?? ""}
        </Text>
        <View class="mt-1 flex-row flex-wrap items-center gap-3">
          <If when={playable()}>
            <Button
              variant="primary"
              size="lg"
              icon="play"
              label={props.item.resumeMs > 0 ? "Resume" : "Play"}
              onPress={() => play(props.item)}
            />
          </If>
          <Button
            variant={playable() ? "secondary" : "primary"}
            size="lg"
            icon="info"
            label="View Details"
            onPress={() => openItem(props.item)}
          />
        </View>
      </View>
    </Artwork>
  );
}

function PosterRail(props: { title: string; items: MediaItem[]; kinds: MediaKind[] }) {
  const items = () => props.items.filter((item) => props.kinds.includes(item.kind));
  return (
    <If when={items().length > 0}>
      <Rail title={props.title} items={items()} shape={props.kinds.includes("album") ? "square" : "poster"}>
        {(item) => <PosterCard item={item()} onPress={() => openItem(item())} />}
      </Rail>
    </If>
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

export function Home() {
  const hub = Hub()!;
  const recent = () => hub()?.recentlyAdded ?? [];
  const featured = () => hub()?.continueWatching[0] ?? hub()?.nextUp[0] ?? recent()[0];

  return (
    <If
      when={hub()}
      else={
        <If when={hub.error()} else={<LoadingState label="Loading Home" />}>
          <ErrorState title="Couldn't load Home" error={hub.error()} onRetry={hub.refetch} />
        </If>
      }
    >
      <Scroll testID="home" class="flex-1">
        <If
          when={featured()}
          else={<Empty title="Nothing here yet" hint="Add movies, shows or music to the server to see them here." />}
        >
          {(item) => <Hero item={item()} />}
        </If>
        <View class="gap-8 pb-10 pt-2">
          <WatchRail title="Continue Watching" items={hub()?.continueWatching ?? []} />
          <WatchRail title="Next Up" items={hub()?.nextUp ?? []} />
          <PosterRail title="Recently Added Movies" items={recent()} kinds={["movie"]} />
          <PosterRail title="Recently Added Shows" items={recent()} kinds={["series", "season", "episode"]} />
          <PosterRail title="Recently Added Music" items={recent()} kinds={["album"]} />
        </View>
      </Scroll>
    </If>
  );
}
