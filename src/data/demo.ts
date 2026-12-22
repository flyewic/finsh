// Demo Preview: the sample library behind the same interface as a server, with no network.
import sampleClip from "../assets/sample.mp4";
import { albums, type DemoEpisode, type DemoItem, type DemoSeason, movies, shows } from "../fixtures";
import type { Chapter, ItemDetail, ItemPage, LibraryView, MediaItem, Sort, Track } from "../types";
import type { Source } from "./source";

const libraries: (LibraryView & { items: DemoItem[] })[] = [
  { id: "movies", name: "Movies", kind: "movies", items: movies },
  { id: "shows", name: "Shows", kind: "shows", items: shows },
  { id: "music", name: "Music", kind: "music", items: albums },
];
const allItems = libraries.flatMap((library) => library.items);

const compare: Record<Sort, (a: DemoItem, b: DemoItem) => number> = {
  added: (a, b) => b.addedAt.localeCompare(a.addedAt),
  title: (a, b) => a.title.localeCompare(b.title),
  year: (a, b) => b.year - a.year,
  rating: (a, b) => (b.communityRating ?? 0) - (a.communityRating ?? 0),
};

const haystack = (item: DemoItem) =>
  [
    item.title,
    item.subtitle,
    item.year,
    ...item.genres,
    ...item.people.map((person) => person.name),
    ...(item.seasons ?? []).flatMap((season) => season.episodes.map((episode) => episode.title)),
    ...(item.tracks ?? []).map((track) => track.title),
  ]
    .join("\n")
    .toLowerCase();

const haystacks = new Map<string, string>(allItems.map((item) => [item.id, haystack(item)]));

const audioTracks: Track[] = [{ index: 1, title: "English AAC Stereo", language: "eng", codec: "aac", isDefault: true }];
const subtitleTracks: Track[] = [{ index: 2, title: "English", language: "eng", codec: "vtt", isDefault: false }];

const chapters: Chapter[] = [
  { name: "Opening", startMs: 0 },
  { name: "Middle", startMs: 12_000 },
  { name: "End", startMs: 24_000 },
];

const SAMPLE_VTT = `WEBVTT

00:00:01.000 --> 00:00:06.000
This is the sample clip Demo Preview plays.

00:00:08.000 --> 00:00:14.000
Connect a server to watch your own library.
`;

const notFound = () => new Error("Not in the sample library");

export function demoSource(): Source {
  // What the user marks lasts as long as the demo.
  const marked = new Map<string, boolean>();
  const favorites = new Set<string>();
  const progress = (entry: { id: string; played: boolean; resumeMs: number }) => ({
    played: marked.get(entry.id) ?? entry.played,
    resumeMs: marked.has(entry.id) ? 0 : entry.resumeMs,
  });

  const toItem = (item: DemoItem): MediaItem => {
    const unplayed = item.seasons?.flatMap((season) => season.episodes).filter((episode) => !progress(episode).played);
    return {
      id: item.id,
      kind: item.kind,
      title: item.title,
      subtitle: item.subtitle,
      year: item.year,
      runtimeMs: item.runtimeMs,
      ...progress(item),
      isFavorite: favorites.has(item.id),
      ...(unplayed && { unplayedCount: unplayed.length, played: unplayed.length === 0 }),
      overview: item.overview,
      art: item.art,
    };
  };

  const toEpisode = (item: DemoItem, season: DemoSeason, episode: DemoEpisode): MediaItem => ({
    id: episode.id,
    kind: "episode",
    title: episode.title,
    subtitle: item.title,
    year: item.year,
    runtimeMs: episode.runtimeMs,
    ...progress(episode),
    isFavorite: favorites.has(episode.id),
    seriesId: item.id,
    seasonNumber: season.number,
    episodeNumber: episode.number,
    overview: episode.overview,
    art: item.art,
  });

  const toTrack = (album: DemoItem, track: { number: number; title: string; runtimeMs: number }): MediaItem => ({
    id: `${album.id}-${track.number}`,
    kind: "audio",
    title: track.title,
    subtitle: album.subtitle,
    year: album.year,
    runtimeMs: track.runtimeMs,
    resumeMs: 0,
    played: marked.get(`${album.id}-${track.number}`) ?? false,
    isFavorite: favorites.has(`${album.id}-${track.number}`),
    art: album.art,
  });

  const episodesOf = (item: DemoItem) =>
    (item.seasons ?? []).flatMap((season) =>
      season.episodes.map((episode) => ({ item, season, view: toEpisode(item, season, episode) })),
    );
  const find = (id: string) => {
    const item = allItems.find((candidate) => candidate.id === id);
    if (item) return { item, view: toItem(item) };
    const episode = shows.flatMap(episodesOf).find((entry) => entry.view.id === id);
    if (episode) return episode;
    for (const album of albums) {
      const track = album.tracks?.find((candidate) => `${album.id}-${candidate.number}` === id);
      if (track) return { item: album, view: toTrack(album, track) };
    }
    return undefined;
  };
  const series = (id: string) => {
    const item = shows.find((show) => show.id === id);
    if (!item) throw notFound();
    return item;
  };

  return {
    async home() {
      const next = shows.flatMap((show) => episodesOf(show).find((entry) => !entry.view.played)?.view ?? []);
      return {
        libraries: libraries.map(({ id, name, kind }) => ({ id, name, kind })),
        continueWatching: [...next, ...movies.map(toItem)].filter((item) => item.resumeMs > 0),
        nextUp: next.filter((item) => item.resumeMs === 0),
        latest: libraries.map(({ id, name, kind, items }) => ({
          library: { id, name, kind },
          items: [...items].sort(compare.added).map(toItem),
        })),
      };
    },
    async items({ parentId, kinds = [], search = "", genre, watched = "all", favorites: onlyFavorites, sort, start, limit }): Promise<ItemPage> {
      const parent = allItems.find((item) => item.id === parentId);
      if (parent?.tracks) {
        const tracks = parent.tracks.map((track) => toTrack(parent, track));
        return { items: tracks.slice(start, start + limit), total: tracks.length };
      }
      const words = search.toLowerCase().split(/\s+/).filter(Boolean);
      const found = (parentId ? (libraries.find((library) => library.id === parentId)?.items ?? []) : allItems)
        .filter((item) => (!kinds.length || kinds.includes(item.kind)) && (!genre || item.genres.includes(genre)) && (!onlyFavorites || favorites.has(item.id)))
        .filter((item) => !words.length || words.every((word) => (haystacks.get(item.id) ?? "").includes(word)))
        .sort(compare[sort]);
      if (watched === "all") {
        return { items: found.slice(start, start + limit).map(toItem), total: found.length };
      }
      const views = found.map(toItem).filter((item) => item.played === (watched === "watched"));
      return { items: views.slice(start, start + limit), total: views.length };
    },
    async detail(id): Promise<ItemDetail> {
      const found = find(id);
      if (!found) throw notFound();
      const { item, view } = found;
      const video = item.kind === "movie" || view.kind === "episode";
      return {
        ...view,
        officialRating: item.officialRating,
        communityRating: item.communityRating,
        genres: item.genres,
        studios: [],
        people: item.people.map((person) => ({ ...person, id: person.name, kind: "Actor" })),
        audioTracks: video ? audioTracks : [],
        subtitleTracks: video ? subtitleTracks : [],
        chapters: video ? chapters : [],
        links: [],
        providerIds: {},
      };
    },
    async setPlayed(id, played) {
      const show = shows.find((candidate) => candidate.id === id);
      if (show) {
        for (const entry of episodesOf(show)) marked.set(entry.view.id, played);
        return;
      }
      for (const candidate of shows) {
        const season = candidate.seasons?.find((s) => `${candidate.id}-s${s.number}` === id);
        if (season) {
          for (const episode of season.episodes) marked.set(episode.id, played);
          return;
        }
      }
      marked.set(id, played);
    },
    async setFavorite(id, favorite) {
      if (favorite) favorites.add(id);
      else favorites.delete(id);
    },
    async createPlaylist() {
      return "demo-playlist";
    },
    async addToPlaylist() {},
    async similar(id) {
      const item = find(id)?.item;
      return allItems
        .filter((other) => other !== item && other.genres.some((genre) => item?.genres.includes(genre)))
        .map(toItem);
    },
    async personItems(name) {
      return allItems.filter((item) => item.people.some((person) => person.name === name)).map(toItem);
    },
    async segments() {
      return [{ kind: "intro", startMs: 2000, endMs: 8000 }];
    },
    async seasons(id) {
      const item = series(id);
      return (item.seasons ?? []).map(
        (season): MediaItem => ({
          id: `${id}-s${season.number}`,
          kind: "season",
          title: `Season ${season.number}`,
          seasonNumber: season.number,
          unplayedCount: season.episodes.filter((episode) => !progress(episode).played).length,
          runtimeMs: 0,
          resumeMs: 0,
          played: season.episodes.every((episode) => progress(episode).played),
          isFavorite: false,
          art: item.art,
        }),
      );
    },
    async episodes(id, seasonId) {
      return episodesOf(series(id))
        .filter((entry) => `${id}-s${entry.season.number}` === seasonId)
        .map((entry) => entry.view);
    },
    async plan(itemId) {
      const found = find(itemId);
      if (!found) throw notFound();
      return {
        itemId,
        playSessionId: `demo-${itemId}`,
        mediaSourceId: itemId,
        playMethod: "direct_play",
        streamUrl: sampleClip,
        durationMs: found.view.runtimeMs,
        audioTracks,
        subtitleTracks,
        chapters,
      };
    },
    // The clip stands in for every item, so where it stopped says nothing about them.
    report: async () => {},
    previewSheet: () => "",
    subtitles: async () => SAMPLE_VTT,
    audioUrl: () => sampleClip,
  };
}
