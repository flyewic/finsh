import { computed, signal, View } from "nsh";
import { albums, movies, shows } from "../fixtures";
import { plural } from "../format";
import type { MediaItem } from "../types";
import { MediaGrid } from "../ui/MediaGrid";
import { Empty, Page } from "../ui/Page";
import { Segmented } from "../ui/Segmented";
import { Select } from "../ui/Select";

type LibrarySection = "movies" | "shows" | "music";
type Watched = "all" | "unwatched" | "watched";
type Sort = "added" | "title" | "year" | "rating";

const libraries: Record<LibrarySection, { title: string; noun: string; items: MediaItem[] }> = {
  movies: { title: "Movies", noun: "movie", items: movies },
  shows: { title: "Shows", noun: "show", items: shows },
  music: { title: "Music", noun: "album", items: albums },
};

const compare: Record<Sort, (a: MediaItem, b: MediaItem) => number> = {
  added: (a, b) => b.addedAt.localeCompare(a.addedAt),
  title: (a, b) => a.title.localeCompare(b.title),
  year: (a, b) => b.year - a.year,
  rating: (a, b) => (b.communityRating ?? 0) - (a.communityRating ?? 0),
};

const ALL_GENRES = "all";

export function Library(props: { section: LibrarySection }) {
  const { section } = props; // A route's section never changes.
  const library = libraries[section];
  const watched = signal<Watched>("all");
  const genre = signal(ALL_GENRES);
  const sort = signal<Sort>("added");

  const genres = [...new Set(library.items.flatMap((item) => item.genres))].sort();
  const items = computed(() =>
    library.items
      .filter((item) => watched() === "all" || item.played === (watched() === "watched"))
      .filter((item) => genre() === ALL_GENRES || item.genres.includes(genre()))
      .sort(compare[sort()]),
  );

  return (
    <Page
      title={library.title}
      detail={plural(items().length, library.noun)}
      tools={
        <View class="flex-row flex-wrap items-center gap-2">
          {section !== "music" && (
            <Segmented
              label="Show"
              options={[
                { value: "all", label: "All" },
                { value: "unwatched", label: "Unwatched" },
                { value: "watched", label: "Watched" },
              ]}
              value={watched()}
              onChange={(value) => watched.set(value)}
            />
          )}
          <Select
            label="Genre"
            options={[
              { value: ALL_GENRES, label: "All genres" },
              ...genres.map((name) => ({ value: name, label: name })),
            ]}
            value={genre()}
            onChange={(value) => genre.set(value)}
          />
          <Select
            label="Sort by"
            options={[
              { value: "added", label: "Recently added" },
              { value: "title", label: "Title" },
              { value: "year", label: "Newest first" },
              ...(section === "music" ? [] : [{ value: "rating" as const, label: "Top rated" }]),
            ]}
            value={sort()}
            onChange={(value) => sort.set(value)}
          />
        </View>
      }
    >
      <MediaGrid
        testID="library-grid"
        items={items()}
        empty={<Empty title="Nothing matches" hint="Try another genre or watched filter." />}
      />
    </Page>
  );
}
