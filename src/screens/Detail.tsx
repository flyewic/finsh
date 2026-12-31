import { computed, type JSX, openUrl, platform, resource, safeArea, Scroll, signal, Text, untracked, View } from "nsh";
import { Avatar } from "nsh/base";
import { createAction, createCachedResource } from "../data/async";
import { errorText } from "../data/bridge";
import { clock, episodeCode, isSafeHttpUrl, percent, plural, runtime } from "../format";
import { dataVersion, mode, nav, openGenre, openItem, openPerson, play, source } from "../store";
import { currentTrack, playTracks } from "../player/music";
import { admin, isAdmin, ratingsFor, savedRatingKeys } from "../integrations";
import { isCompact, isTv, scale } from "../layout";
import { ASPECT, barInset, pageInset } from "../theme";
import type { ItemDetail, MediaItem, Person, Track } from "../types";
import { Artwork } from "../ui/Artwork";
import { Button, focusRing, IconButton } from "../ui/Button";
import { PosterCard } from "../ui/Cards";
import { Icon } from "../ui/Icon";
import { FavoriteButton, WatchedButton } from "../ui/Marks";
import { Notice } from "../ui/Notice";
import { OptionSwitch } from "../ui/OptionSwitch";
import { Pill } from "../ui/Pill";
import { ProgressBar } from "../ui/ProgressBar";
import { Rail } from "../ui/Rail";
import { ErrorState, LoadingState } from "../ui/Status";
import { Press } from "../ui/Press";

/** More seasons than this go in a drop-down. */
const MAX_SEASON_TABS = 5;
const INITIAL_EPISODES = 25;
const EPISODE_STEP = 25;
const INITIAL_TRACKS = 30;
const TRACK_STEP = 30;

function Section(props: { title: string; children?: JSX.Element }) {
  return (
    <View class="gap-3" style={{ paddingHorizontal: pageInset() }}>
      <Text role="header" class="text-base font-semibold text-foreground-strong">
        {props.title}
      </Text>
      {props.children}
    </View>
  );
}

/** A season's episodes, and which of them to play next. */
function createSeasons(seriesId: string) {
  const library = source();
  const selected = signal("");
  const next = signal<MediaItem | undefined>(undefined);

  const seasonsRes = resource(dataVersion, async (version) => {
    const list = await library.seasons(seriesId);
    const home = (list.find((season) => !season.played && season.unplayedCount !== 0) ?? list[0])?.id ?? "";
    const current = untracked(selected);
    if (!current || !list.some((season) => season.id === current)) selected.set(home);
    if (!home) next.set(undefined);
    return { list, home, version };
  });
  const episodes = resource(
    () => {
      const data = seasonsRes();
      const id = selected();
      return data && id ? { id, home: data.home, version: data.version } : null;
    },
    async ({ id, home }) => {
      const list = await library.episodes(seriesId, id);
      if (id === home) {
        next.set(list.find((item) => item.resumeMs > 0) ?? list.find((item) => !item.played) ?? list[0]);
      }
      return { id, list };
    },
  );
  const seasons = Object.assign(() => seasonsRes()?.list, {
    error: () => seasonsRes.error(),
    refetch: () => seasonsRes.refetch(),
  });

  return {
    seasons,
    episodes,
    next: () => next(),
    selected: () => selected(),
    select: (id: string) => selected.set(id),
    /** Undefined while another season's episodes are on their way. */
    current: () => (episodes()?.id === selected() ? episodes()?.list : undefined),
  };
}
type Seasons = ReturnType<typeof createSeasons>;

function EpisodeRow(props: { episode: MediaItem; onError: (error: unknown) => void }) {
  const prefix = () => (props.episode.episodeNumber !== undefined ? `${props.episode.episodeNumber}. ` : "");
  const accessible = () =>
    props.episode.episodeNumber !== undefined
      ? `Play episode ${props.episode.episodeNumber}, ${props.episode.title}`
      : `Play ${props.episode.title}`;
  return (
    <View class="flex-row items-center gap-2">
      <Press
        accessibilityLabel={accessible()}
        onPress={() => play(props.episode)}
        class={`-ml-2 min-w-0 flex-1 flex-row items-center gap-4 rounded-lg p-2 hover:bg-accent active:bg-secondary ${focusRing}`}
      >
        <View style={{ width: isCompact() ? 128 : 176 * scale(), aspectRatio: ASPECT.wide }}>
          <Artwork
            art={props.episode.art}
            url={props.episode.wideUrl}
            class="flex-1 rounded-md border border-white/10"
          >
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
              {`${prefix()}${props.episode.title}`}
            </Text>
            <If when={props.episode.played}>
              <Icon name="check" class="tint-primary" />
            </If>
          </View>
          <Text class="text-xs text-muted-foreground">
            {`${runtime(props.episode.runtimeMs)}${props.episode.played ? " · Watched" : ""}`}
          </Text>
          <If when={props.episode.overview}>
            {(overview) => <Text class="line-clamp-2 text-sm text-foreground">{overview()}</Text>}
          </If>
        </View>
      </Press>
      <WatchedButton
        item={props.episode}
        name={props.episode.episodeNumber !== undefined ? `episode ${props.episode.episodeNumber}` : props.episode.title}
        onError={props.onError}
        class="size-11 shrink-0 pointer-fine:size-9"
      />
    </View>
  );
}

function Episodes(props: { model: Seasons; onError: (error: unknown) => void }) {
  const { model } = props;
  const options = computed(() => (model.seasons() ?? []).map((season) => ({ value: season.id, label: season.title })));
  const failed = () => model.seasons.error() ?? model.episodes.error();
  const episodeLimit = signal(INITIAL_EPISODES);
  const selectSeason = (id: string) => {
    episodeLimit.set(INITIAL_EPISODES);
    model.select(id);
  };
  const visibleEpisodes = computed(() => (model.current() ?? []).slice(0, episodeLimit()));
  const remainingEpisodes = computed(() => Math.max(0, (model.current()?.length ?? 0) - visibleEpisodes().length));
  return (
    <Section title="Episodes">
      <If when={options().length > 1}>
        <View class="flex-row">
          <OptionSwitch
            label="Season"
            options={options()}
            value={model.selected()}
            onChange={selectSeason}
            maxSegmented={MAX_SEASON_TABS}
          />
        </View>
      </If>
      <If
        when={model.current()}
        else={
          <If
            when={failed()}
            else={
              <If
                when={model.seasons()?.length === 0}
                else={<LoadingState label="Loading episodes" />}
              >
                <Text class="text-sm text-muted-foreground">No episodes on the server yet.</Text>
              </If>
            }
          >
            <ErrorState
              title="Couldn't load the episodes"
              error={failed()}
              onRetry={() => (model.seasons.error() ? model.seasons : model.episodes).refetch()}
            />
          </If>
        }
      >
        <View class="gap-1">
          <Each of={visibleEpisodes()} key={(episode) => episode.id}>
            {(episode) => <EpisodeRow episode={episode()} onError={props.onError} />}
          </Each>
          <If when={remainingEpisodes() > 0}>
            <Button
              label={`Show ${Math.min(EPISODE_STEP, remainingEpisodes())} more episodes`}
              onPress={() => episodeLimit.update((n) => n + EPISODE_STEP)}
              class="mt-2 self-start"
            />
          </If>
        </View>
      </If>
    </Section>
  );
}

function AlbumTracks(props: { id: string }) {
  const { id } = props;
  const library = source();
  const tracks = resource(dataVersion, async () => {
    const page = await library.items({ parentId: id, kinds: ["audio"], sort: "title", start: 0, limit: 200 });
    return page.items;
  });
  const trackLimit = signal(INITIAL_TRACKS);
  const visibleTracks = computed(() => (tracks() ?? []).slice(0, trackLimit()));
  const remainingTracks = computed(() => Math.max(0, (tracks()?.length ?? 0) - visibleTracks().length));
  return (
    <Section title="Tracks">
      <If
        when={tracks()}
        else={
          <If when={tracks.error()} else={<LoadingState label="Loading tracks" />}>
            <ErrorState title="Couldn't load the tracks" error={tracks.error()} onRetry={tracks.refetch} />
          </If>
        }
      >
        <If
          when={tracks()?.length}
          else={<Text class="text-sm text-muted-foreground">The server lists no tracks for this album.</Text>}
        >
          <View class="gap-2">
            <Button
              variant="primary"
              icon="play"
              label="Play Album"
              onPress={() => playTracks(tracks()!, 0)}
              class="self-start"
            />
            <View>
              <Each of={visibleTracks()} key={(track) => track.id}>
                {(track, index) => {
                  const active = () => currentTrack()?.id === track().id;
                  return (
                    <Press
                      accessibilityLabel={`Play ${track().title}`}
                      onPress={() => playTracks(tracks()!, index())}
                      class={`min-h-11 flex-row items-center gap-3 rounded-lg px-2 hover:bg-muted/60 active:bg-muted ${focusRing}`}
                    >
                      <Text
                        class={`w-6 text-right text-sm tabular-nums ${active() ? "font-semibold text-primary" : "text-muted-foreground"}`}
                      >
                        {index() + 1}
                      </Text>
                      <Text
                        class={`flex-1 truncate text-sm ${active() ? "font-semibold text-primary" : "text-foreground-strong"}`}
                      >
                        {track().title}
                      </Text>
                      <Text class="text-sm tabular-nums text-muted-foreground">{clock(track().runtimeMs)}</Text>
                    </Press>
                  );
                }}
              </Each>
            </View>
            <If when={remainingTracks() > 0}>
              <Button
                label={`Show ${Math.min(TRACK_STEP, remainingTracks())} more tracks`}
                onPress={() => trackLimit.update((n) => n + TRACK_STEP)}
                class="mt-2 self-start"
              />
            </If>
          </View>
        </If>
      </If>
    </Section>
  );
}

function Cast(props: { people: Person[] }) {
  // One person can hold several credits.
  const personId = (key: string) => key.slice(key.indexOf(":") + 1);
  const credits = computed(() => props.people.map((person, i) => ({ ...person, id: `${i}:${person.id}` })));
  return (
    <Rail title="Cast and Crew" items={credits()} shape="person">
      {(person) => (
        <Press
          accessibilityLabel={`${person().name}, ${person().role}`}
          onPress={() => openPerson({ id: personId(person().id), name: person().name })}
          class={`items-center gap-2 rounded-lg hover:opacity-80 active:opacity-70 ${focusRing}`}
        >
          <Avatar
            src={person().imageUrl}
            name={person().name}
            accessibilityLabel=""
            class="overflow-hidden rounded-full border border-white/10 bg-muted"
            style={{ width: 80 * scale(), height: 80 * scale() }}
            imageClass="object-cover"
            fallbackClass="items-center justify-center text-lg font-semibold text-muted-foreground"
          />
          <View class="w-full gap-0.5">
            <Text class="line-clamp-2 text-center text-sm font-medium text-foreground-strong">{person().name}</Text>
            <Text class="line-clamp-2 text-center text-xs text-muted-foreground">{person().role}</Text>
          </View>
        </Press>
      )}
    </Rail>
  );
}

/** Loads after the page itself, and stays away when there's nothing to show. */
function Similar(props: { id: string }) {
  const { id } = props;
  const library = source();
  const similar = resource(dataVersion, () => library.similar(id));
  return (
    <If when={similar()?.length}>
      <Rail title="More Like This" items={similar()!} shape="poster">
        {(item) => <PosterCard item={item()} onPress={() => openItem(item())} />}
      </Rail>
    </If>
  );
}

function Fact(props: { label: string; value: string }) {
  return (
    <If when={props.value}>
      <View class="flex-row gap-4">
        <Text class="text-sm text-muted-foreground" style={{ width: 96 * scale() }}>{props.label}</Text>
        <Text class="flex-1 text-sm text-foreground">{props.value}</Text>
      </View>
    </If>
  );
}

const trackList = (tracks: Track[]) => tracks.map((track) => track.title).join(", ");

function Info(props: { item: ItemDetail }) {
  const directors = computed(() =>
    props.item.people.filter((person) => person.kind === "Director").map((person) => person.name).join(", "),
  );
  const safeLinks = computed(() => props.item.links.filter((link) => isSafeHttpUrl(link.url)));
  return (
    <If when={directors() || props.item.studios.length || props.item.audioTracks.length || props.item.subtitleTracks.length || safeLinks().length}>
      <Section title="Details">
        <View class="gap-2" style={{ maxWidth: 680 * scale() }}>
          <Fact label="Director" value={directors()} />
          <Fact label="Studio" value={props.item.studios.join(", ")} />
          <Fact label="Audio" value={trackList(props.item.audioTracks)} />
          <Fact label="Subtitles" value={trackList(props.item.subtitleTracks)} />
          <If when={safeLinks().length > 0}>
            <View class="mt-2 flex-row flex-wrap gap-2">
              <Each of={safeLinks()} key={(link) => link.label}>
                {(link) => (
                  <Pill
                    label={link().label}
                    onPress={() => {
                      if (isSafeHttpUrl(link().url)) void openUrl(link().url).catch(() => {});
                    }}
                  />
                )}
              </Each>
            </View>
          </If>
        </View>
      </Section>
    </If>
  );
}

/** Scores from the sites set up in Settings. They arrive after the page. */
function Scores(props: { item: ItemDetail }) {
  const ratings = resource(
    () => (savedRatingKeys().tvdb || savedRatingKeys().mdblist ? props.item.id : null),
    () => ratingsFor(untracked(() => props.item)),
  );
  return (
    <If when={ratings()?.length}>
      <View role="group" accessibilityLabel="Ratings" class="flex-row flex-wrap gap-x-6 gap-y-3">
        <Each of={ratings()} key={(rating) => rating.site}>
          {(rating) => (
            <View class="gap-0.5">
              <Text class="text-base font-semibold tabular-nums text-foreground-strong">{rating().score}</Text>
              <Text class="text-xs text-muted-foreground">{rating().site}</Text>
            </View>
          )}
        </Each>
      </View>
    </If>
  );
}

function CollectionItems(props: { id: string; title: string }) {
  const items = resource(dataVersion, () =>
    source()
      .items({
        parentId: props.id,
        kinds: ["movie", "series", "episode", "album", "audio"],
        sort: "title",
        start: 0,
        limit: 100,
      })
      .then((page) => page.items),
  );
  return (
    <If when={items()?.length}>
      <Rail title={props.title} items={items()!} shape="poster">
        {(item) => (
          <PosterCard
            item={item()}
            onPress={() => {
              const current = item();
              if (current.kind === "audio") {
                const tracks = (items() ?? []).filter((i) => i.kind === "audio");
                const idx = tracks.findIndex((t) => t.id === current.id);
                playTracks(tracks, Math.max(0, idx));
              } else {
                openItem(current);
              }
            }}
          />
        )}
      </Rail>
    </If>
  );
}

function PlaylistPicker(props: { itemId: string; onDone: (msg: string) => void; onError: (err: unknown) => void }) {
  const playlists = resource(dataVersion, () =>
    source()
      .items({ kinds: ["playlist"], sort: "title", start: 0, limit: 50 })
      .then((page) => page.items),
  );
  const action = createAction();

  async function add(playlistId: string, name: string) {
    await action.run(async () => {
      try {
        await source().addToPlaylist(playlistId, [props.itemId]);
        if (!action.disposed()) props.onDone(`Added to "${name}".`);
      } catch (err) {
        if (!action.disposed()) props.onError(err);
      }
    });
  }

  return (
    <View class="gap-2 rounded-lg border border-border-strong bg-card p-3">
      <Text class="text-xs font-semibold text-muted-foreground">Add to Playlist</Text>
      <If when={playlists.loading() && !playlists()}>
        <Text class="text-xs text-muted-foreground">Loading playlists...</Text>
      </If>
      <If when={playlists.error()}>
        {(err) => <Text class="text-xs text-destructive">{errorText(err())}</Text>}
      </If>
      <If when={playlists()}>
        {(list) => (
          <If
            when={list().length > 0}
            else={<Text class="text-xs text-muted-foreground">No playlists yet. Create one in Collections.</Text>}
          >
            <View class="flex-row flex-wrap gap-2">
              <Each of={list()} key={(pl) => pl.id}>
                {(pl) => (
                  <Button
                    label={pl().title}
                    busy={action.busy()}
                    onPress={() => void add(pl().id, pl().title)}
                  />
                )}
              </Each>
            </View>
          </If>
        )}
      </If>
    </View>
  );
}

function Loaded(props: { item: ItemDetail }) {
  const { id, kind } = untracked(() => props.item); // A refresh never changes these.
  const series = kind === "series" ? createSeasons(id) : undefined;
  const target = (): MediaItem | undefined =>
    series ? series.next() : kind === "movie" || kind === "episode" ? props.item : undefined;
  const playLabel = (item: MediaItem) =>
    `${item.resumeMs > 0 ? "Resume" : "Play"}${series ? ` ${episodeCode(item)}` : ""}`;
  const length = () => {
    if (series) return series.seasons() ? plural(series.seasons()!.length, "season") : "";
    return props.item.runtimeMs ? runtime(props.item.runtimeMs) : "";
  };
  const action = createAction();
  const playlistOpen = signal(false);
  const failed = (error: unknown) => action.setNotice(errorText(error));
  const markSize = "size-12 pointer-fine:size-11";
  const pictureHeight = () =>
    isTv() ? 260 * scale() : (isCompact() ? 320 : 400) + barInset();
  const poster = () => (kind === "episode" ? undefined : props.item.posterUrl);

  return (
    <Scroll testID="detail" bounces={!platform.desktop} class="flex-1">
      <Artwork art={props.item.art} url={props.item.wideUrl}>
        <View
          class="flex-row items-end gap-6 bg-linear-to-t from-background to-transparent pb-6"
          style={{ minHeight: pictureHeight(), paddingHorizontal: pageInset() }}
        >
          <If when={!isCompact() && kind !== "episode"}>
            <View style={{ width: isTv() ? 140 * scale() : 180, aspectRatio: kind === "album" ? ASPECT.square : ASPECT.poster }}>
              <Artwork art={props.item.art} url={poster()} class="flex-1 rounded-lg border border-white/15" />
            </View>
          </If>
          <View class="flex-1 gap-3">
            <If when={kind === "episode" && props.item.subtitle}>
              <Press
                role="link"
                disabled={!props.item.seriesId}
                accessibilityLabel={`Go to ${props.item.subtitle}`}
                onPress={() => props.item.seriesId && openItem({ id: props.item.seriesId })}
                hitSlop={8}
                class={`group self-start rounded-sm ${focusRing}`}
              >
                <Text class="text-sm font-semibold text-foreground-strong group-hover:underline">
                  {`${props.item.subtitle} · ${episodeCode(props.item)}`}
                </Text>
              </Press>
            </If>
            <Text role="header" class="text-3xl font-bold leading-tight text-white md:text-4xl md:leading-tight">
              {props.item.title}
            </Text>
            {/* Jellyfin falls back to the year here, which the pills already show. */}
            <If when={kind !== "episode" && props.item.subtitle !== String(props.item.year) && props.item.subtitle}>
              {(line) => <Text class="text-sm text-foreground">{line()}</Text>}
            </If>
            <View class="flex-row flex-wrap gap-2">
              <If when={props.item.year}>{(year) => <Pill label={String(year())} />}</If>
              <If when={props.item.officialRating}>{(rating) => <Pill label={rating()} />}</If>
              <If when={length()}>{(text) => <Pill label={text()} />}</If>
              <If when={props.item.communityRating}>
                {(score) => (
                  <Pill
                    icon="star"
                    iconClass="tint-warning"
                    label={score().toFixed(1)}
                    accessibilityLabel={`Community score ${score().toFixed(1)} out of 10`}
                  />
                )}
              </If>
              <If when={props.item.criticRating !== undefined}>
                <Pill label={`Critics ${props.item.criticRating}%`} />
              </If>
              <Each of={props.item.genres}>{(genre) => <Pill label={genre()} onPress={() => openGenre(genre())} />}</Each>
            </View>
          </View>
        </View>
      </Artwork>

      <View class="gap-8 pb-12 pt-2">
        <View style={{ paddingHorizontal: pageInset() }}>
          <View class="gap-4" style={{ maxWidth: 680 * scale() }}>
            <View class="flex-row flex-wrap items-center gap-3">
              <If when={target()}>
                {(item) => (
                  <>
                    <Button
                      variant="primary"
                      size="lg"
                      icon="play"
                      label={playLabel(item())}
                      onPress={() => play(item())}
                      testID="play"
                      primary
                    />
                    <If when={item().resumeMs > 0}>
                      <Button size="lg" label="Start Over" onPress={() => play(item(), 0)} />
                      <View class="w-[160px] gap-1.5 px-1">
                        <ProgressBar value={percent(item().resumeMs, item().runtimeMs)} label="Watched" />
                        <Text class="text-xs text-muted-foreground">
                          {`${runtime(item().runtimeMs - item().resumeMs)} left`}
                        </Text>
                      </View>
                    </If>
                  </>
                )}
              </If>
              <If when={kind !== "album" && kind !== "box_set" && kind !== "playlist"}>
                <WatchedButton item={props.item} onError={failed} class={markSize} />
              </If>
              <FavoriteButton item={props.item} onError={failed} class={markSize} />
              <If when={mode() === "signedIn" && kind !== "box_set" && kind !== "playlist"}>
                <IconButton
                  icon="plus"
                  label="Add to playlist"
                  onPress={() => playlistOpen.set(!playlistOpen())}
                  class={`rounded-md border border-border-strong bg-card hover:bg-accent ${markSize}`}
                />
              </If>
              <If when={isAdmin()}>
                <IconButton
                  icon="refresh"
                  label="Refresh metadata"
                  disabled={action.busy()}
                  onPress={() => {
                    void action.run(async () => {
                      await admin.refreshItem(props.item.id);
                      action.setNotice("Metadata refresh queued.");
                    });
                  }}
                  class={`rounded-md border border-border-strong bg-card hover:bg-accent ${markSize}`}
                />
              </If>
            </View>
            <If when={playlistOpen()}>
              <PlaylistPicker
                itemId={props.item.id}
                onDone={(msg) => {
                  playlistOpen.set(false);
                  action.setNotice(msg);
                }}
                onError={failed}
              />
            </If>
            <If when={action.notice()}>{(text) => <Notice text={text()} />}</If>
            <Scores item={props.item} />
            <If when={props.item.tagline}>
              {(tagline) => <Text class="text-base font-semibold text-foreground-strong">{tagline()}</Text>}
            </If>
            <If when={props.item.overview}>
              {(overview) => <Text class="text-base leading-relaxed text-foreground">{overview()}</Text>}
            </If>
          </View>
        </View>

        {series && <Episodes model={series} onError={failed} />}
        {kind === "album" && <AlbumTracks id={id} />}
        {(kind === "box_set" || kind === "playlist") && (
          <CollectionItems id={id} title={kind === "box_set" ? "In This Collection" : "Playlist Items"} />
        )}
        <If when={props.item.people.length > 0}>
          <Cast people={props.item.people} />
        </If>
        {(kind === "movie" || kind === "series") && <Similar id={id} />}
        <Info item={props.item} />
      </View>
    </Scroll>
  );
}

export function Detail(props: { id: string }) {
  const { id } = props; // A route's item never changes.
  const library = source();
  const item = createCachedResource(
    dataVersion,
    library.cachedDetail ? () => library.cachedDetail!(id) : undefined,
    () => library.detail(id),
  );
  return (
    <View class="flex-1">
      <If
        when={item()}
        else={
          <If when={item.error()} else={<LoadingState label="Loading details" />}>
            <ErrorState title="Couldn't load this item" error={item.error()} onRetry={item.refetch} />
          </If>
        }
      >
        {(detail) => <Loaded item={detail()} />}
      </If>
      {/* Desktop windows have their back button in the title bar. */}
      {!platform.desktop && (
        <View class="absolute left-3" style={{ top: safeArea().top + 8 }}>
          <IconButton icon="arrowLeft" label="Back" onPress={() => nav.pop()} class="size-11 bg-black/40" />
        </View>
      )}
    </View>
  );
}
