import { Text, View } from "nsh";
import { createDebouncedSignal } from "../data/async";
import { createPager } from "../data/pager";
import { plural } from "../format";
import { seerrUser } from "../integrations";
import { useLibraries } from "../shell/sections";
import { openDiscover, openLibrary } from "../store";
import { Button } from "../ui/Button";
import { MediaGrid } from "../ui/MediaGrid";
import { Empty, PageHeader } from "../ui/Page";
import { SearchField } from "../ui/SearchField";

const TYPING_PAUSE_MS = 250;

export function Search(props: { text?: string }) {
  const libraries = useLibraries();
  const input = createDebouncedSignal((props.text ?? "").trim(), TYPING_PAUSE_MS);
  /** What was asked for: `input` once the typing pauses. */
  const query = () => input.value().trim();

  function change(value: string, immediate = false) {
    if (immediate || !value.trim()) input.setImmediate(value);
    else input.set(value);
  }

  const pager = createPager(() => (query() ? { search: query(), sort: "title" } : null));
  const settled = () => query() !== "" && !pager.loading() && !pager.error();

  return (
    <MediaGrid
      testID="search-results"
      pager={pager}
      header={
        <PageHeader
          title="Search"
          detail={settled() ? plural(pager.total(), "result") : undefined}
          tools={
            <SearchField
              testID="search-input"
              label="Search every library"
              placeholder="Movies, shows and music"
              value={input.raw()}
              onChange={(value) => change(value)}
              onSubmit={() => change(input.raw(), true)}
              autoFocus
            />
          }
        />
      }
      empty={
        <If
          when={query() !== ""}
          else={
            <View class="gap-3">
              <Text class="text-sm font-medium text-muted-foreground">Browse a library</Text>
              <View class="flex-row flex-wrap gap-2">
                <Each of={libraries()} key={(library) => library.id}>
                  {(library) => <Button label={library().name} onPress={() => openLibrary(library().id)} />}
                </Each>
              </View>
            </View>
          }
        >
          <If when={settled()}>
            <View class="items-center">
              <Empty title="No results" hint={`Nothing on the server matches “${query()}”.`} />
              <If when={seerrUser()}>
                <Button icon="compass" label="Look on Seerr" onPress={() => openDiscover(query())} />
              </If>
            </View>
          </If>
        </If>
      }
    />
  );
}
