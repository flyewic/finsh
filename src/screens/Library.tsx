import { signal, View } from "nsh";
import { createPager } from "../data/pager";
import { plural } from "../format";
import { useLibraries } from "../shell/sections";
import type { LibraryKind, MediaKind, Sort, Watched } from "../types";
import { MediaGrid } from "../ui/MediaGrid";
import { Empty, PageHeader } from "../ui/Page";
import { Segmented } from "../ui/Segmented";
import { Select } from "../ui/Select";

const noun: Record<LibraryKind, string> = {
  movies: "movie",
  shows: "show",
  music: "album",
  live_tv: "channel",
  other: "item",
};

const sorts: { value: Sort; label: string }[] = [
  { value: "added", label: "Recently added" },
  { value: "title", label: "Title" },
  { value: "year", label: "Newest first" },
  { value: "rating", label: "Top rated" },
];

const watchedOptions: { value: Watched; label: string }[] = [
  { value: "all", label: "All" },
  { value: "unwatched", label: "Unwatched" },
  { value: "watched", label: "Watched" },
];

const FAVORITE_KINDS: MediaKind[] = ["movie", "series", "episode", "album"];

/** A grid of everything in a library or a genre, with ways to narrow and order it. */
function Browse(props: {
  title: string;
  noun: string;
  parentId?: string;
  genre?: string;
  favorites?: boolean;
  watchable: boolean;
  shape?: "poster" | "square";
}) {
  const sort = signal<Sort>("added");
  const watched = signal<Watched>("all");
  const pager = createPager(() => ({
    parentId: props.parentId,
    genre: props.genre,
    ...(props.favorites && { favorites: true, kinds: FAVORITE_KINDS }),
    watched: watched(),
    sort: sort(),
  }));

  return (
    <MediaGrid
      testID="library-grid"
      pager={pager}
      shape={props.shape}
      header={
        <PageHeader
          title={props.title}
          detail={pager.starting() || pager.error() ? undefined : plural(pager.total(), props.noun)}
          tools={
            <View class="flex-row flex-wrap items-center gap-2">
              <If when={props.watchable}>
                <Segmented label="Show" options={watchedOptions} value={watched()} onChange={(value) => watched.set(value)} />
              </If>
              <Select label="Sort by" options={sorts} value={sort()} onChange={(value) => sort.set(value)} />
            </View>
          }
        />
      }
      empty={
        <If
          when={watched() === "all"}
          else={<Empty title={`Nothing ${watched()}`} hint="Choose All to see everything here." />}
        >
          <If
            when={props.favorites}
            else={<Empty title="Nothing here yet" hint="Items show up once the server has scanned them." />}
          >
            <Empty title="No favorites yet" hint="Press the heart on a movie, show or album to keep it here." />
          </If>
        </If>
      }
    />
  );
}

export function Library(props: { id: string }) {
  const { id } = props; // A route's library never changes.
  const libraries = useLibraries();
  const library = () => libraries().find((candidate) => candidate.id === id);
  return (
    <Browse
      title={library()?.name ?? "Library"}
      noun={noun[library()?.kind ?? "other"]}
      parentId={id}
      watchable={library()?.kind !== "music"}
      shape={library()?.kind === "music" ? "square" : "poster"}
    />
  );
}

/** What the user marked with a heart, across every library. */
export function Favorites() {
  return <Browse title="Favorites" noun="item" favorites watchable />;
}

/** One genre across every library. */
export function Genre(props: { genre: string }) {
  return <Browse title={props.genre} noun="item" genre={props.genre} watchable />;
}
