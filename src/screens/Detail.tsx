import { type JSX, platform, safeArea, Scroll, signal, Text, View } from "nsh";
import { Button as BaseButton } from "nsh/base";
import { findItem, nextEpisode } from "../fixtures";
import { percent, plural, runtime, trackTime } from "../format";
import { nav } from "../store";
import { ASPECT, isCompact, pageInset } from "../theme";
import type { Episode, MediaItem } from "../types";
import { Artwork } from "../ui/Artwork";
import { Button, focusRing, IconButton } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { Notice } from "../ui/Notice";
import { Empty } from "../ui/Page";
import { Pill } from "../ui/Pill";
import { ProgressBar } from "../ui/ProgressBar";
import { Segmented } from "../ui/Segmented";

const rowClass = `flex-row items-center rounded-lg hover:bg-accent active:bg-secondary ${focusRing}`;

function Section(props: { title: string; children?: JSX.Element }) {
  return (
    <View class="gap-3">
      <Text role="header" class="text-lg font-semibold text-foreground-strong">
        {props.title}
      </Text>
      {props.children}
    </View>
  );
}

function EpisodeRow(props: { item: MediaItem; episode: Episode; onPlay: () => void }) {
  return (
    <BaseButton
      accessibilityLabel={`Play episode ${props.episode.number}, ${props.episode.title}`}
      onPress={props.onPlay}
      class={`${rowClass} -mx-2 gap-4 p-2`}
    >
      <View style={{ width: isCompact() ? 128 : 176, aspectRatio: ASPECT.wide }}>
        <Artwork art={props.item.art} class="flex-1 rounded-md border border-white/10">
          <If when={props.episode.resumeMs > 0}>
            <ProgressBar
              value={percent(props.episode.resumeMs, props.episode.runtimeMs)}
              label="Watched"
              class="absolute inset-x-2 bottom-2"
            />
          </If>
        </Artwork>
      </View>
      <View class="flex-1 gap-1">
        <View class="flex-row items-center gap-2">
          <Text class="shrink truncate text-sm font-semibold text-foreground-strong">
            {`${props.episode.number}. ${props.episode.title}`}
          </Text>
          <If when={props.episode.played}>
            <Icon name="check" class="tint-primary" />
          </If>
        </View>
        <Text class="text-xs text-muted-foreground">
          {`${runtime(props.episode.runtimeMs)}${props.episode.played ? " · Watched" : ""}`}
        </Text>
        <Text class="line-clamp-2 text-sm text-foreground">{props.episode.overview}</Text>
      </View>
    </BaseButton>
  );
}

function Episodes(props: { item: MediaItem; onPlay: () => void }) {
  const seasons = props.item.seasons ?? [];
  const selected = signal(String(nextEpisode(props.item)?.season ?? seasons[0]?.number));
  const episodes = () => seasons.find((season) => String(season.number) === selected())?.episodes;
  return (
    <Section title="Episodes">
      {seasons.length > 1 && (
        <Segmented
          label="Season"
          options={seasons.map((season) => ({ value: String(season.number), label: `Season ${season.number}` }))}
          value={selected()}
          onChange={(value) => selected.set(value)}
        />
      )}
      <View class="gap-1">
        <Each of={episodes()} key={(episode) => episode.id}>
          {(episode) => <EpisodeRow item={props.item} episode={episode()} onPlay={props.onPlay} />}
        </Each>
      </View>
    </Section>
  );
}

function Tracks(props: { item: MediaItem; onPlay: () => void }) {
  return (
    <Section title="Tracks">
      <View>
        <Each of={props.item.tracks}>
          {(track) => (
            <BaseButton
              accessibilityLabel={`Play ${track().title}`}
              onPress={props.onPlay}
              class={`${rowClass} -mx-2 min-h-11 gap-3 px-2`}
            >
              <Text class="w-6 text-right text-sm tabular-nums text-muted-foreground">{track().number}</Text>
              <Text class="flex-1 truncate text-sm text-foreground-strong">{track().title}</Text>
              <Text class="text-sm tabular-nums text-muted-foreground">{trackTime(track().runtimeMs)}</Text>
            </BaseButton>
          )}
        </Each>
      </View>
    </Section>
  );
}

function playLabel(item: MediaItem): string {
  const next = nextEpisode(item);
  if (next) return `${next.episode.resumeMs > 0 ? "Resume" : "Play"} S${next.season} E${next.episode.number}`;
  return item.resumeMs > 0 ? "Resume" : "Play";
}

function lengthLabel(item: MediaItem): string {
  if (item.kind === "series") return plural(item.seasons?.length ?? 0, "season");
  if (item.kind === "album") return `${plural(item.tracks?.length ?? 0, "track")}, ${runtime(item.runtimeMs)}`;
  return runtime(item.runtimeMs);
}

function ItemDetail(props: { item: MediaItem }) {
  const { item } = props; // A route's item never changes.
  const notice = signal("");
  const play = () => notice.set("Playback isn't available in this build yet.");
  const progress = percent(item.resumeMs, item.runtimeMs);

  return (
    <Scroll testID="detail" class="flex-1">
      <Artwork art={item.art} url={item.backdropUrl}>
        <View
          class="flex-row items-end gap-6 bg-linear-to-t from-background to-transparent pb-6"
          style={{ minHeight: isCompact() ? 320 : 400, paddingHorizontal: pageInset() }}
        >
          <If when={!isCompact()}>
            <View style={{ width: 180, aspectRatio: item.kind === "album" ? ASPECT.square : ASPECT.poster }}>
              <Artwork art={item.art} url={item.posterUrl} class="flex-1 rounded-lg border border-white/15" />
            </View>
          </If>
          <View class="flex-1 gap-3">
            <Text role="header" class="text-3xl font-bold leading-tight text-white md:text-4xl md:leading-tight">
              {item.title}
            </Text>
            <Text class="text-sm text-foreground">{item.subtitle}</Text>
            <View class="flex-row flex-wrap gap-2">
              <Pill label={String(item.year)} />
              {item.officialRating && <Pill label={item.officialRating} />}
              <Pill label={lengthLabel(item)} />
              {item.communityRating && (
                <Pill icon="star" iconClass="tint-warning" label={item.communityRating.toFixed(1)} />
              )}
              <Each of={item.genres}>{(genre) => <Pill label={genre()} />}</Each>
            </View>
          </View>
        </View>
      </Artwork>

      <View class="gap-8 pb-12 pt-2" style={{ paddingHorizontal: pageInset() }}>
        <View class="max-w-[680px] gap-4">
          <View class="flex-row items-center gap-4">
            <Button variant="primary" size="lg" icon="play" label={playLabel(item)} onPress={play} testID="play" />
            {progress > 0 && (
              <View class="max-w-[200px] flex-1 gap-1.5">
                <ProgressBar value={progress} label="Watched" />
                <Text class="text-xs text-muted-foreground">{`${runtime(item.runtimeMs - item.resumeMs)} left`}</Text>
              </View>
            )}
          </View>
          <If when={notice()}>{(text) => <Notice text={text()} />}</If>
          <Text class="text-base leading-relaxed text-foreground">{item.overview}</Text>
        </View>

        {item.seasons && <Episodes item={item} onPlay={play} />}
        {item.tracks && <Tracks item={item} onPlay={play} />}

        {item.people.length > 0 && (
          <Section title="Cast">
            <View class="flex-row flex-wrap gap-x-8 gap-y-4">
              <Each of={item.people}>
                {(person) => (
                  <View class="gap-0.5">
                    <Text class="text-sm font-medium text-foreground-strong">{person().name}</Text>
                    <Text class="text-xs text-muted-foreground">{person().role}</Text>
                  </View>
                )}
              </Each>
            </View>
          </Section>
        )}
      </View>
    </Scroll>
  );
}

export function Detail(props: { id: string }) {
  const item = findItem(props.id);
  return (
    <View class="flex-1">
      {item ? (
        <ItemDetail item={item} />
      ) : (
        <Empty title="Item not found" hint="It may have been removed from the library." />
      )}
      {/* Desktop windows have their back button in the title bar. */}
      {!platform.desktop && (
        <View class="absolute left-3" style={{ top: safeArea().top + 8 }}>
          <IconButton icon="arrowLeft" label="Back" onPress={() => nav.pop()} class="size-11 bg-black/40" />
        </View>
      )}
    </View>
  );
}
