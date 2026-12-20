import { cleanup, signal, Text, View } from "nsh";
import { Input } from "nsh/base";
import { createPager } from "../data/pager";
import { plural } from "../format";
import { useLibraries } from "../shell/sections";
import { openLibrary } from "../store";
import { pageInset } from "../theme";
import { Button, IconButton } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { MediaGrid } from "../ui/MediaGrid";
import { Empty, Page } from "../ui/Page";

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
        <View class="h-12 max-w-[560px] flex-row items-center gap-2 rounded-md border border-input bg-card pl-3 pr-1 focus-within:border-ring focus-within:ring-1 focus-within:ring-ring pointer-fine:h-10">
          <Icon name="search" />
          <Input
            testID="search-input"
            accessibilityLabel="Search every library"
            placeholder="Movies, shows and music"
            value={text()}
            onChange={({ value }) => change(value)}
            onSubmit={() => change(text(), 0)}
            autoFocus
            autoCapitalize="none"
            autoCorrect={false}
            returnKeyType="search"
            class="flex-1 text-base text-foreground-strong placeholder:text-muted-foreground pointer-fine:text-sm"
          />
          <If when={text() !== ""}>
            <IconButton icon="close" label="Clear search" onPress={() => change("")} />
          </If>
        </View>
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
              <Empty title="No results" hint={`Nothing on the server matches “${query()}”.`} />
            </If>
          }
        />
      </If>
    </Page>
  );
}
