import { cleanup, computed, resource, signal, View } from "nsh";
import { createDebouncedSignal } from "../data/async";
import type { Feed } from "../data/seerr";
import { unique } from "../data/seerr";
import { seerr } from "../integrations";
import { cardGap, pageInset, railCardWidth } from "../theme";
import type { SeerrTitle } from "../types";
import { Button } from "../ui/Button";
import { Empty, Page } from "../ui/Page";
import { Rail } from "../ui/Rail";
import { SearchField } from "../ui/SearchField";
import { SeerrCard } from "../ui/SeerrCard";
import { ErrorState, LoadingState, SkeletonRow } from "../ui/Status";

const TYPING_PAUSE_MS = 400;
const PAGE_SIZE = 20;

const Loading = () => (
  <LoadingState label="Loading titles">
    <SkeletonRow title width={railCardWidth("poster")} height={railCardWidth("poster") * 1.5} />
  </LoadingState>
);

function Row(props: { title: string; load: () => Promise<SeerrTitle[]>; quiet?: boolean }) {
  const { load } = props;
  const titles = resource(load);
  return (
    <If
      when={titles()}
      else={
        <If when={titles.error()} else={<If when={!props.quiet}><Loading /></If>}>
          <ErrorState title={`Couldn't load ${props.title}`} error={titles.error()} onRetry={titles.refetch} />
        </If>
      }
    >
      <If when={titles()!.length > 0}>
        <Rail title={props.title} items={titles()!} shape="poster">
          {(title) => <SeerrCard title={title()} />}
        </Rail>
      </If>
    </If>
  );
}

function Results(props: { text: string }) {
  const { text } = props;
  const more = signal<SeerrTitle[]>([]);
  const page = signal(1);
  const state = signal<"idle" | "loading" | "end" | "failed">("idle");
  const first = resource(() => seerr.search(text));
  const all = computed(() => unique([...(first() ?? []), ...more()]));
  const hasMore = () => state() !== "end" && (page() > 1 || (first()?.length ?? 0) >= PAGE_SIZE);
  let disposed = false;
  cleanup(() => {
    disposed = true;
  });

  async function loadMore() {
    if (state() === "loading" || disposed) return;
    state.set("loading");
    try {
      const next = await seerr.search(text, page() + 1);
      if (disposed) return;
      const before = all().length;
      page.set(page() + 1);
      more.set([...more(), ...next]);
      state.set(next.length >= PAGE_SIZE && all().length > before ? "idle" : "end");
    } catch {
      if (!disposed) state.set("failed");
    }
  }

  return (
    <If
      when={first()}
      else={
        <If when={first.error()} else={<Loading />}>
          <ErrorState title="Couldn't search Seerr" error={first.error()} onRetry={first.refetch} />
        </If>
      }
    >
      <If when={all().length > 0} else={<Empty title="No results" hint={`Seerr knows nothing called “${text}”.`} />}>
        <View class="gap-8" style={{ paddingHorizontal: pageInset() }}>
          <View testID="seerr-results" class="flex-row flex-wrap" style={{ columnGap: cardGap(), rowGap: 24 }}>
            <Each of={all()} key={(title) => title.id}>
              {(title) => (
                <View style={{ width: railCardWidth("poster") }}>
                  <SeerrCard title={title()} />
                </View>
              )}
            </Each>
          </View>
          <If when={hasMore()}>
            <Button
              label={state() === "failed" ? "Try Again" : "Show More"}
              busy={state() === "loading"}
              onPress={() => void loadMore()}
              class="self-center"
            />
          </If>
        </View>
      </If>
    </If>
  );
}

const feeds: { feed: Feed; title: string }[] = [
  { feed: "trending", title: "Trending" },
  { feed: "movies", title: "Popular Movies" },
  { feed: "tv", title: "Popular Shows" },
];

/** What the library doesn't have yet, to look through and request. */
export function Discover(props: { text?: string }) {
  const input = createDebouncedSignal((props.text ?? "").trim(), TYPING_PAUSE_MS);
  const query = () => input.value().trim();
  function change(value: string, immediate = false) {
    if (immediate || !value.trim()) input.setImmediate(value);
    else input.set(value);
  }
  return (
    <Page
      testID="discover"
      title="Discover"
      tools={
        <SearchField
          testID="discover-input"
          label="Search Seerr"
          placeholder="Movies and shows to request"
          value={input.raw()}
          onChange={(value) => change(value)}
          onSubmit={() => change(input.raw(), true)}
        />
      }
    >
      <View class="gap-8 pb-12 pt-1">
        <Each of={[query()]} key={(value) => value}>
          {(value) => (
            <If
              when={value()}
              else={
                <View class="gap-8">
                  <Row title="Requests" load={seerr.requests} quiet />
                  <Each of={feeds} key={({ feed }) => feed}>
                    {(row) => <Row title={row().title} load={() => seerr.discover(row().feed)} />}
                  </Each>
                </View>
              }
            >
              <Results text={value()} />
            </If>
          )}
        </Each>
      </View>
    </Page>
  );
}
