import { type JSX, Text, View } from "nsh";
import { Button } from "nsh/base";
import { cardSubtitle, entrySubtitle, percent, runtime } from "../format";
import { ASPECT, type CardShape } from "../theme";
import type { MediaItem, WatchEntry } from "../types";
import { Artwork } from "./Artwork";
import { focusRing } from "./Button";
import { Icon } from "./Icon";
import { ProgressBar } from "./ProgressBar";

/** Artwork with two lines under it. The whole card is one button. */
function Card(props: {
  label: string;
  title: string;
  subtitle: string;
  item: MediaItem;
  shape: CardShape;
  onPress: () => void;
  children?: JSX.Element;
}) {
  return (
    <Button
      accessibilityLabel={props.label}
      onPress={props.onPress}
      class={`group gap-2 rounded-lg transition-transform duration-150 active:scale-[0.97] motion-reduce:active:scale-100 ${focusRing}`}
    >
      <View style={{ aspectRatio: ASPECT[props.shape] }}>
        <Artwork
          art={props.item.art}
          url={props.shape === "wide" ? props.item.backdropUrl : props.item.posterUrl}
          class="flex-1 rounded-lg border border-white/10 group-hover:border-white/40"
        >
          {props.children}
        </Artwork>
      </View>
      <View class="gap-0.5">
        <Text class="truncate text-sm font-medium text-foreground-strong">{props.title}</Text>
        <Text class="truncate text-xs text-muted-foreground">{props.subtitle}</Text>
      </View>
    </Button>
  );
}

/** 2:3 for movies and shows, square for albums. */
export function PosterCard(props: { item: MediaItem; onPress: () => void }) {
  const progress = () => percent(props.item.resumeMs, props.item.runtimeMs);
  return (
    <Card
      label={`${props.item.title}, ${cardSubtitle(props.item)}${props.item.played ? ", watched" : ""}`}
      title={props.item.title}
      subtitle={cardSubtitle(props.item)}
      item={props.item}
      shape={props.item.kind === "album" ? "square" : "poster"}
      onPress={props.onPress}
    >
      <If when={!props.item.posterUrl}>
        <View class={`absolute inset-x-0 bottom-0 p-2 md:p-3 ${progress() > 0 ? "pb-5 md:pb-5" : ""}`}>
          <Text class="line-clamp-3 text-sm font-bold leading-tight md:text-base md:leading-tight text-white/90">{props.item.title}</Text>
        </View>
      </If>
      <If when={props.item.played}>
        <View class="absolute right-2 top-2 size-5 items-center justify-center rounded-full bg-primary">
          <Icon name="check" class="size-3 tint-primary-foreground" />
        </View>
      </If>
      <If when={progress() > 0}>
        <ProgressBar value={progress()} label="Watched" class="absolute inset-x-2 bottom-2" />
      </If>
    </Card>
  );
}

/** 16:9, for something to resume or start next. */
export function WatchCard(props: { entry: WatchEntry; onPress: () => void }) {
  const source = () => props.entry.episode ?? props.entry.item;
  const left = () => source().runtimeMs - source().resumeMs;
  return (
    <Card
      label={`${props.entry.item.title}, ${entrySubtitle(props.entry)}`}
      title={props.entry.item.title}
      subtitle={entrySubtitle(props.entry)}
      item={props.entry.item}
      shape="wide"
      onPress={props.onPress}
    >
      <View class="absolute inset-x-0 bottom-0 gap-2 bg-linear-to-t from-black/70 to-transparent p-3 pt-8">
        <Text class="text-xs font-medium text-white">
          {source().resumeMs > 0 ? `${runtime(left())} left` : runtime(source().runtimeMs)}
        </Text>
        <If when={source().resumeMs > 0}>
          <ProgressBar value={percent(source().resumeMs, source().runtimeMs)} label="Watched" />
        </If>
      </View>
    </Card>
  );
}
