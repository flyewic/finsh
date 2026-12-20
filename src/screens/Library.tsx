import { signal, View } from "nsh";
import { createPager } from "../data/pager";
import { plural } from "../format";
import { useLibraries } from "../shell/sections";
import type { LibraryKind, Sort } from "../types";
import { MediaGrid } from "../ui/MediaGrid";
import { Empty, Page } from "../ui/Page";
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

export function Library(props: { id: string }) {
  const { id } = props; // A route's library never changes.
  const libraries = useLibraries();
  const library = () => libraries().find((candidate) => candidate.id === id);
  const sort = signal<Sort>("added");
  const pager = createPager(() => ({ parentId: id, sort: sort() }));

  return (
    <Page
      title={library()?.name ?? "Library"}
      detail={pager.starting() || pager.error() ? undefined : plural(pager.total(), noun[library()?.kind ?? "other"])}
      tools={
        <View class="flex-row">
          <Select label="Sort by" options={sorts} value={sort()} onChange={(value) => sort.set(value)} />
        </View>
      }
    >
      <MediaGrid
        testID="library-grid"
        pager={pager}
        empty={<Empty title="Nothing here yet" hint="Items show up once the server has scanned them." />}
      />
    </Page>
  );
}
