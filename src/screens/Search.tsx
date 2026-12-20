import { cleanup, signal, Text, View } from "nsh";
import { createPager } from "../data/pager";
import { plural } from "../format";
import { seerrUser } from "../integrations";
import { useLibraries } from "../shell/sections";
import { openDiscover, openLibrary } from "../store";
import { pageInset } from "../theme";
import { Button } from "../ui/Button";
import { MediaGrid } from "../ui/MediaGrid";
import { Empty, Page } from "../ui/Page";
import { SearchField } from "../ui/SearchField";

const TYPING_PAUSE_MS = 250;

export function Search(props: { text?: string }) {
  const libraries = useLibraries();
  const text = signal(props.text ?? "");
  /** What was asked for: `text` once the typing pauses. */
  const query = signal(props.text ?? "");
  let timer: ReturnType<typeof setTimeout> | undefined;
  cleanup(() => clearTimeout(timer));

  function change(value: string, wait = TYPING_PAUSE_MS) {
    text.set(value);
    clearTimeout(timer);
    const next = value.trim();
    if (!next || !wait) query.set(next);
    else timer = setTimeout(() => query.set(next), wait);
  }

  const pager = createPager(() => (query() ? { search: query(), sort: "title" } : null));
  const settled = () => query() !== "" && !pager.loading() && !pager.error();

  return (
    <Page
      title="Search"
      detail={settled() ? plural(pager.total(), "result") : undefined}
      tools={
        <SearchField
          testID="search-input"
          label="Search every library"
          placeholder="Movies, shows and music"
          value={text()}
          onChange={(value) => change(value)}
          onSubmit={() => change(text(), 0)}
          autoFocus
        />
      }
    >
      <If
        when={query() !== ""}
        else={
          <View class="gap-3" style={{ paddingHorizontal: pageInset() }}>
            <Text class="text-sm font-medium text-muted-foreground">Browse a library</Text>
            <View class="flex-row flex-wrap gap-2">
              <Each of={libraries()} key={(library) => library.id}>
                {(library) => <Button label={library().name} onPress={() => openLibrary(library().id)} />}
              </Each>
            </View>
          </View>
        }
      >
        <MediaGrid
          testID="search-results"
          pager={pager}
          empty={
            <If when={settled()}>
              <View class="items-center">
                <Empty title="No results" hint={`Nothing on the server matches “${query()}”.`} />
                <If when={seerrUser()}>
                  <Button icon="compass" label="Look on Seerr" onPress={() => openDiscover(query())} />
                </If>
              </View>
            </If>
          }
        />
      </If>
    </Page>
  );
}
