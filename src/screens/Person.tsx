import { resource } from "nsh";
import type { Pager } from "../data/pager";
import { plural } from "../format";
import { dataVersion, source } from "../store";
import { MediaGrid } from "../ui/MediaGrid";
import { Empty, PageHeader } from "../ui/Page";

/** Everything on the server someone worked on. */
export function Person(props: { id: string; name: string }) {
  const { id } = props; // A route's person never changes.
  const library = source();
  const work = resource(dataVersion, () => library.personItems(id));
  /** All of it comes at once. */
  const pager: Pager = {
    items: () => work() ?? [],
    total: () => work()?.length ?? 0,
    loading: () => false,
    starting: () => !work() && !work.error(),
    error: () => work.error(),
    loadMore: () => {},
    retry: () => void work.refetch(),
  };
  return (
    <MediaGrid
      testID="person-grid"
      pager={pager}
      header={<PageHeader title={props.name} detail={work() ? plural(pager.total(), "title") : undefined} />}
      empty={<Empty title="Nothing else here" hint="No other title on the server credits them." />}
    />
  );
}
