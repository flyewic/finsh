import { platform, resource, safeArea, Scroll, signal, Text, View } from "nsh";
import { errorText } from "../data/bridge";
import { plural } from "../format";
import { requestTitle, seerr, seerrStatusOf } from "../integrations";
import { isCompact, scale } from "../layout";
import { nav, openSearch } from "../store";
import { ASPECT, barInset, pageInset } from "../theme";
import type { SeerrTitle } from "../types";
import { Artwork } from "../ui/Artwork";
import { Button, focusRing, IconButton } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { Notice } from "../ui/Notice";
import { Pill } from "../ui/Pill";
import { Press } from "../ui/Press";
import { StatusBadge } from "../ui/SeerrCard";
import { ErrorState, LoadingState } from "../ui/Status";

/** Which seasons to ask for. All of them to begin with. */
function Seasons(props: { title: SeerrTitle; busy: boolean; onRequest: (seasons: number[]) => void }) {
  const { tmdbId } = props.title;
  const seasons = resource(() => seerr.seasons(tmdbId));
  const left = signal<number[]>([]);
  const chosen = () => (seasons() ?? []).map((season) => season.number).filter((number) => !left().includes(number));
  const toggle = (number: number) =>
    left.set(left().includes(number) ? left().filter((other) => other !== number) : [...left(), number]);
  return (
    <If
      when={seasons()}
      else={
        <If when={seasons.error()} else={<LoadingState label="Loading seasons" />}>
          <ErrorState title="Couldn't load the seasons" error={seasons.error()} onRetry={seasons.refetch} />
        </If>
      }
    >
      <View class="gap-4">
        <View role="group" accessibilityLabel="Seasons" class="overflow-hidden rounded-lg border border-border-strong bg-card">
          <Each of={seasons()} key={(season) => season.number}>
            {(season) => {
              const on = () => !left().includes(season().number);
              return (
                <Press
                  role="checkbox"
                  accessibilityState={{ checked: on() }}
                  accessibilityLabel={season().name}
                  onPress={() => toggle(season().number)}
                  style={{ minHeight: 44 * scale() }}
                  class={`flex-row items-center gap-3 px-4 hover:bg-accent active:bg-secondary ${focusRing}`}
                >
                  <View
                    class={`size-5 items-center justify-center rounded-sm border ${on() ? "border-primary bg-primary" : "border-border-strong"}`}
                  >
                    <If when={on()}>
                      <Icon name="check" class="size-3.5 tint-primary-foreground" />
                    </If>
                  </View>
                  <Text class="flex-1 text-sm font-medium text-foreground-strong">{season().name}</Text>
                  <If when={season().episodes}>
                    {(count) => <Text class="text-sm text-muted-foreground">{plural(count(), "episode")}</Text>}
                  </If>
                </Press>
              );
            }}
          </Each>
        </View>
        <Button
          variant="primary"
          size="lg"
          icon="plus"
          label={chosen().length ? `Request ${plural(chosen().length, "Season")}` : "Choose a Season"}
          busy={props.busy || !chosen().length}
          onPress={() => props.onRequest(chosen())}
          class="self-start"
          primary
        />
      </View>
    </If>
  );
}

/** A title on Seerr, and the way to ask for it. */
export function Title(props: { title: SeerrTitle }) {
  const { title } = props; // A route's title never changes.
  const busy = signal(false);
  const notice = signal("");
  const status = () => seerrStatusOf(title);
  const here = () => status() === "available" || status() === "partially_available";
  const open = () => status() === "unknown" || status() === "declined" || (title.kind === "tv" && status() === "partially_available");

  async function request(seasons?: number[]) {
    if (busy()) return;
    busy.set(true);
    notice.set("");
    try {
      await requestTitle(title, seasons);
    } catch (error) {
      notice.set(errorText(error));
    } finally {
      busy.set(false);
    }
  }

  return (
    <View class="flex-1" style={{ paddingTop: "env(safe-area-inset-top)" }}>
      <Scroll testID="seerr-title" class="flex-1">
        <View
          class={`gap-6 pb-12 ${platform.desktop ? "" : "pt-14"} ${isCompact() ? "" : "flex-row"}`}
          style={{ paddingHorizontal: pageInset(), ...(platform.desktop && { paddingTop: barInset() + 16 }) }}
        >
          <View style={{ width: (isCompact() ? 140 : 220) * scale(), aspectRatio: ASPECT.poster }}>
            <Artwork art={title.art} url={title.posterUrl} class="flex-1 rounded-lg border border-white/15" />
          </View>
          <View class={`gap-4 ${isCompact() ? "" : "min-w-0 flex-1"}`} style={{ maxWidth: 620 * scale() }}>
            <Text role="header" class="text-3xl font-bold leading-tight text-foreground-strong">
              {title.title}
            </Text>
            <View class="flex-row flex-wrap items-center gap-2">
              <Pill label={title.kind === "movie" ? "Movie" : "Show"} />
              <If when={title.year}>{(year) => <Pill label={String(year())} />}</If>
              <If when={title.rating}>
                {(score) => (
                  <Pill
                    icon="star"
                    iconClass="tint-warning"
                    label={score().toFixed(1)}
                    accessibilityLabel={`TMDB score ${score().toFixed(1)} out of 10`}
                  />
                )}
              </If>
              <StatusBadge status={status()} />
            </View>
            <If when={title.overview}>
              {(overview) => <Text class="text-base leading-relaxed text-foreground">{overview()}</Text>}
            </If>
            <If when={here()}>
              <Button icon="search" label="Find in Library" onPress={() => openSearch(title.title)} class="self-start" />
            </If>
            <If when={open()}>
              <If
                when={title.kind === "tv"}
                else={
                  <Button
                    variant="primary"
                    size="lg"
                    icon="plus"
                    label="Request"
                    busy={busy()}
                    onPress={() => void request()}
                    class="self-start"
                    primary
                  />
                }
              >
                <Seasons title={title} busy={busy()} onRequest={(seasons) => void request(seasons)} />
              </If>
            </If>
            <If when={notice()}>{(text) => <Notice text={text()} />}</If>
          </View>
        </View>
      </Scroll>
      {!platform.desktop && (
        <View class="absolute left-3" style={{ top: safeArea().top + 8 }}>
          <IconButton icon="arrowLeft" label="Back" onPress={() => nav.pop()} class="size-11" />
        </View>
      )}
    </View>
  );
}
