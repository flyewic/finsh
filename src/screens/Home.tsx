import { safeArea, Scroll, Text, View } from "nsh";
import { continueWatching, featured, movies, nextEpisode, nextUp, recentlyAdded, shows, albums } from "../fixtures";
import { runtime } from "../format";
import { openItem, openSection } from "../store";
import { isCompact, pageInset } from "../theme";
import { Artwork } from "../ui/Artwork";
import { Button, IconButton } from "../ui/Button";
import { PosterCard, WatchCard } from "../ui/Cards";
import { Rail } from "../ui/Rail";

function Hero() {
  const next = nextEpisode(featured);
  return (
    <Artwork art={featured.art} url={featured.backdropUrl} class="justify-end">
      <View
        class="justify-end gap-3 bg-linear-to-t from-background to-transparent pb-6"
        style={{ minHeight: isCompact() ? 400 : 440, paddingHorizontal: pageInset() }}
      >
        <Text role="header" class="max-w-[640px] text-4xl font-bold leading-tight text-white md:text-5xl md:leading-tight">
          {featured.title}
        </Text>
        <Text class="text-sm font-medium text-foreground">
          {[featured.year, featured.officialRating, ...featured.genres].join(" · ")}
        </Text>
        <Text class="line-clamp-3 max-w-[560px] text-base leading-normal text-foreground">{featured.overview}</Text>
        <View class="mt-1 flex-row flex-wrap items-center gap-3">
          <Button
            variant="primary"
            size="lg"
            icon="info"
            label="View Details"
            onPress={() => openItem(featured)}
          />
          <If when={next}>
            {(up) => (
              <Text class="text-sm text-muted-foreground">
                {`S${up().season} E${up().episode.number}, ${runtime(up().episode.runtimeMs - up().episode.resumeMs)} left`}
              </Text>
            )}
          </If>
        </View>
      </View>
    </Artwork>
  );
}

export function Home() {
  return (
    <View class="flex-1">
      <Scroll testID="home" class="flex-1">
        <Hero />
        <View class="gap-8 pb-10 pt-2">
          <Rail title="Continue Watching" items={continueWatching} shape="wide">
            {(entry) => <WatchCard entry={entry()} onPress={() => openItem(entry().item)} />}
          </Rail>
          <Rail title="Next Up" items={nextUp} shape="wide">
            {(entry) => <WatchCard entry={entry()} onPress={() => openItem(entry().item)} />}
          </Rail>
          <Rail title="Recently Added Movies" items={recentlyAdded(movies)} shape="poster">
            {(item) => <PosterCard item={item()} onPress={() => openItem(item())} />}
          </Rail>
          <Rail title="Recently Added Shows" items={recentlyAdded(shows)} shape="poster">
            {(item) => <PosterCard item={item()} onPress={() => openItem(item())} />}
          </Rail>
          <Rail title="Recently Added Music" items={recentlyAdded(albums)} shape="square">
            {(item) => <PosterCard item={item()} onPress={() => openItem(item())} />}
          </Rail>
        </View>
      </Scroll>
      {/* The tab bar has no room for Settings, so phones reach it from here. */}
      <If when={isCompact()}>
        <View class="absolute right-3" style={{ top: safeArea().top + 8 }}>
          <IconButton icon="settings" label="Settings" onPress={() => openSection("settings")} class="size-11 bg-black/40" />
        </View>
      </If>
    </View>
  );
}
