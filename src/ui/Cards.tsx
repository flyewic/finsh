import { computed, type JSX, platform, Text, View } from "nsh";
import { play } from "../store";
import { cardSubtitle, cardTitle, percent, runtime } from "../format";
import { isTv } from "../layout";
import { ASPECT, type CardShape } from "../theme";
import type { MediaItem } from "../types";
import { Artwork } from "./Artwork";
import { focusLift, focusRing } from "./Button";
import { Icon } from "./Icon";
import { ProgressBar } from "./ProgressBar";
import { Press } from "./Press";

const progress = (item: MediaItem) => percent(item.resumeMs, item.runtimeMs);

/** Artwork with two lines under it. The whole card is one button. */
function Card(props: { item: MediaItem; shape: CardShape; onPress: () => void; children?: JSX.Element }) {
  const title = computed(() => cardTitle(props.item));
  const subtitle = computed(() => cardSubtitle(props.item));
  const label = () => [title(), subtitle(), props.item.played && "watched"].filter(Boolean).join(", ");
  return (
    <Press
      accessibilityLabel={label()}
      onPress={props.onPress}
      class={`group gap-2 rounded-lg transition-transform duration-150 active:scale-[0.97] motion-reduce:active:scale-100 ${focusRing} ${isTv() ? focusLift : ""}`}
    >
      <View style={{ aspectRatio: ASPECT[props.shape] }}>
        <Artwork
          art={props.item.art}
          url={props.shape === "wide" ? props.item.wideUrl : props.item.posterUrl}
          class="flex-1 rounded-lg border border-white/10 group-hover:border-white/40"
        >
          {props.children}
        </Artwork>
      </View>
      <View class="gap-0.5">
        <Text class="truncate text-sm font-medium text-foreground-strong">{title()}</Text>
        <Text class="truncate text-xs text-muted-foreground">{subtitle()}</Text>
      </View>
    </Press>
  );
}

/** The round button on a card that skips its details. */
function PlayButton(props: { item: MediaItem; class: string }) {
  return (
    <Press
      hint={props.item.resumeMs > 0 ? "Resume" : "Play"}
      accessibilityLabel={`${props.item.resumeMs > 0 ? "Resume" : "Play"} ${cardTitle(props.item)}`}
      onPress={() => play(props.item)}
      class={`absolute top-2 size-11 items-center justify-center rounded-full border border-white/20 bg-black/60 transition duration-150 hover:border-primary hover:bg-primary active:scale-[0.97] motion-reduce:active:scale-100 pointer-fine:size-9 ${focusRing} ${props.class}`}
    >
      <Icon name="play" class="size-4 tint-white" />
    </Press>
  );
}

/** 2:3 for movies and shows, square for albums. A mouse over a movie also gets a play button. */
export function PosterCard(props: { item: MediaItem; onPress: () => void }) {
  return (
    <View class="group">
      <Poster item={props.item} onPress={props.onPress} />
      <If when={props.item.kind === "movie" && platform.desktop && !isTv()}>
        <PlayButton
          item={props.item}
          class="left-2 opacity-0 focus-visible:opacity-100 group-hover:opacity-100"
        />
      </If>
    </View>
  );
}

function Poster(props: { item: MediaItem; onPress: () => void }) {
  const watched = computed(() => progress(props.item));
  const title = computed(() => cardTitle(props.item));
  return (
    <Card item={props.item} shape={props.item.kind === "album" ? "square" : "poster"} onPress={props.onPress}>
      <If when={!props.item.posterUrl}>
        <View class={`absolute inset-x-0 bottom-0 p-2 md:p-3 ${watched() > 0 ? "pb-5 md:pb-5" : ""}`}>
          <Text class="line-clamp-3 text-sm font-bold leading-tight md:text-base md:leading-tight text-white/90">
            {title()}
          </Text>
        </View>
      </If>
      <If when={props.item.played}>
        <View class="absolute right-2 top-2 size-5 items-center justify-center rounded-full bg-primary">
          <Icon name="check" class="size-3 tint-primary-foreground" />
        </View>
      </If>
      <If when={watched() > 0}>
        <ProgressBar value={watched()} label="Watched" class="absolute inset-x-2 bottom-2" />
      </If>
    </Card>
  );
}

/** 16:9, for something to resume or start next. The card opens its details, the button on it plays. */
export function WatchCard(props: { item: MediaItem; onPress: () => void }) {
  const watched = computed(() => progress(props.item));
  return (
    <View>
      <Card item={props.item} shape="wide" onPress={props.onPress}>
        <View class="absolute inset-x-0 bottom-0 gap-2 bg-linear-to-t from-black/70 to-transparent p-3 pt-8">
          <Text class="text-xs font-medium text-white">
            {props.item.resumeMs > 0
              ? `${runtime(props.item.runtimeMs - props.item.resumeMs)} left`
              : runtime(props.item.runtimeMs)}
          </Text>
          <If when={props.item.resumeMs > 0}>
            <ProgressBar value={watched()} label="Watched" />
          </If>
        </View>
      </Card>
      {/* A remote goes card by card. The details open on the same button. */}
      <If when={!isTv()}>
        <PlayButton item={props.item} class="right-2" />
      </If>
    </View>
  );
}
