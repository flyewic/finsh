import { computed, signal, Text, View } from "nsh";
import { Input } from "nsh/base";
import { allItems } from "../fixtures";
import { plural } from "../format";
import type { MediaItem } from "../types";
import { Button, IconButton } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { MediaGrid } from "../ui/MediaGrid";
import { Empty, Page } from "../ui/Page";
import { pageInset } from "../theme";

const genres = [...new Set(allItems.flatMap((item) => item.genres))].sort();

const haystack = (item: MediaItem) =>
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

const index = allItems.map((item) => ({ item, text: haystack(item) }));

/** Items containing every word of `query`, title matches first. */
function search(query: string): MediaItem[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  const inTitle = (item: MediaItem) => words.every((word) => item.title.toLowerCase().includes(word));
  return index
    .filter(({ text }) => words.every((word) => text.includes(word)))
    .map(({ item }) => item)
    .sort((a, b) => Number(inTitle(b)) - Number(inTitle(a)));
}

export function Search() {
  const query = signal("");
  const active = () => query().trim() !== "";
  const results = computed(() => (active() ? search(query()) : []));

  return (
    <Page
      title="Search"
      detail={active() ? plural(results().length, "result") : undefined}
      tools={
        <View class="h-12 max-w-[560px] flex-row items-center gap-2 rounded-md border border-input bg-card pl-3 pr-1 focus-within:border-ring focus-within:ring-1 focus-within:ring-ring pointer-fine:h-10">
          <Icon name="search" />
          <Input
            testID="search-input"
            accessibilityLabel="Search the library"
            placeholder="Titles, people, genres, episodes"
            value={query()}
            onChange={({ value }) => query.set(value)}
            autoFocus
            autoCapitalize="none"
            autoCorrect={false}
            returnKeyType="search"
            class="flex-1 text-base text-foreground-strong placeholder:text-muted-foreground pointer-fine:text-sm"
          />
          <If when={active()}>
            <IconButton icon="close" label="Clear search" onPress={() => query.set("")} />
          </If>
        </View>
      }
    >
      <If
        when={active()}
        else={
          <View class="gap-3" style={{ paddingHorizontal: pageInset() }}>
            <Text class="text-sm font-medium text-muted-foreground">Browse by genre</Text>
            <View class="flex-row flex-wrap gap-2">
              <Each of={genres}>{(genre) => <Button label={genre()} onPress={() => query.set(genre())} />}</Each>
            </View>
          </View>
        }
      >
        <MediaGrid
          testID="search-results"
          items={results()}
          empty={<Empty title="No results" hint={`Nothing in the library matches “${query().trim()}”.`} />}
        />
      </If>
    </Page>
  );
}
