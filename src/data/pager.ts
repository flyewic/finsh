import { batch, effect, type ReadonlyListSource, signal, untracked } from "nsh";
import * as Res from "../std/result";
import { dataVersion, source } from "../store";
import type { ItemQuery, MediaItem } from "../types";

const PAGE_SIZE = 60;

export type PagerQuery = Omit<ItemQuery, "start" | "limit">;

let nextSourceId = 0;

/** Immutable list snapshot so NSH `<List>` can append pages in O(1) without scanning all keys. */
class PagerListSource implements ReadonlyListSource<MediaItem> {
  readonly length: number;
  private readonly id = ++nextSourceId;
  constructor(
    private readonly data: readonly MediaItem[],
    private readonly appendedFromId?: number,
  ) {
    this.length = data.length;
  }
  get snapshotId(): number {
    return this.id;
  }
  at(index: number): MediaItem {
    return this.data[index]!;
  }
  spliceFrom(
    previous: readonly MediaItem[] | ReadonlyListSource<MediaItem>,
  ): readonly [at: number, removed: number, inserted: number] | undefined {
    if (
      this.appendedFromId !== undefined &&
      previous instanceof PagerListSource &&
      previous.id === this.appendedFromId
    ) {
      return [previous.length, 0, this.length - previous.length];
    }
    return undefined;
  }
}

export interface Pager {
  items: () => MediaItem[];
  listSource?: () => ReadonlyListSource<MediaItem>;
  total: () => number;
  loading: () => boolean;
  /** The first page of the first query is still on its way. */
  starting: () => boolean;
  error: () => unknown;
  loadMore: () => void;
  retry: () => void;
}

type PagerStatus =
  | { readonly status: "idle" }
  | { readonly status: "loading" }
  | { readonly status: "ready" }
  | { readonly status: "failed"; readonly error: unknown };

const IDLE: PagerStatus = { status: "idle" };
const LOADING: PagerStatus = { status: "loading" };
const READY: PagerStatus = { status: "ready" };

/**
 * Pages of a library or a search, loaded as the user scrolls. A new query keeps
 * the old items until its first page arrives. Answers to an older query are dropped.
 */
export function createPager(query: () => PagerQuery | null, pageSize = PAGE_SIZE): Pager {
  const items = signal<MediaItem[]>([]);
  const listSource = signal<PagerListSource>(new PagerListSource([]));
  const total = signal(0);
  const status = signal<PagerStatus>(IDLE);
  let next = 0;
  let run = 0;
  const seen = new Set<string>();
  let version = untracked(dataVersion);

  const replaceItems = (nextItems: MediaItem[]) => {
    items.set(nextItems);
    listSource.set(new PagerListSource(nextItems));
  };

  const appendItems = (kept: MediaItem[], added: MediaItem[]) => {
    if (added.length === 0) return;
    const nextItems = [...kept, ...added];
    const prevSourceId = untracked(listSource).snapshotId;
    items.set(nextItems);
    listSource.set(new PagerListSource(nextItems, prevSourceId));
  };

  async function load(current: PagerQuery, start: number, limit = pageSize) {
    const id = ++run;
    const lib = source();
    status.set(LOADING);

    // Stale-while-revalidate: hydrate first page of a library/genre/favorites browse from SQLite.
    let liveDone = false;
    if (start === 0 && !current.search?.trim() && lib.cachedItems) {
      void lib
        .cachedItems({ ...current, start: 0, limit })
        .then((cached) => {
          if (id !== run || liveDone || !cached || cached.items.length === 0) return;
          seen.clear();
          const hydrated: MediaItem[] = [];
          for (const item of cached.items) {
            if (seen.has(item.id)) continue;
            seen.add(item.id);
            hydrated.push(item);
          }
          next = hydrated.length;
          batch(() => {
            replaceItems(hydrated);
            total.set(cached.total);
          });
        })
        .catch(() => {});
    }

    const pageResult = await Res.tryCatchAsync(
      () => lib.items({ ...current, start, limit }),
      (cause) => cause,
    );
    liveDone = true;
    if (id !== run) return;
    if (!pageResult.ok) {
      batch(() => {
        // Items of another query would contradict the filters on screen.
        if (!start) replaceItems([]);
        status.set({ status: "failed", error: pageResult.error });
      });
      return;
    }
    const page = pageResult.value;
    next = start + page.items.length;
    const kept = start ? items() : [];
    if (!start) seen.clear();
    const added: MediaItem[] = [];
    for (const item of page.items) {
      if (seen.has(item.id)) continue;
      seen.add(item.id);
      added.push(item);
    }
    batch(() => {
      // A library that changed between pages can repeat an item.
      if (kept.length) appendItems(kept, added);
      else replaceItems(added);
      total.set(page.items.length ? page.total : next);
      status.set(READY);
    });
  }

  effect(() => {
    const current = query();
    const refresh = dataVersion() !== version;
    version = dataVersion();
    untracked(() => {
      // Refreshing reloads up to 4 pages of what's already on screen without unbounded fetches.
      if (current) {
        const refreshLimit = Math.min(Math.max(pageSize, items().length), pageSize * 4);
        return void load(current, 0, refresh ? refreshLimit : pageSize);
      }
      run++;
      seen.clear();
      batch(() => {
        replaceItems([]);
        total.set(0);
        status.set(IDLE);
      });
    });
  });

  return {
    items: () => items(),
    listSource: () => listSource(),
    total: () => total(),
    loading: () => status().status === "loading",
    /** The first page of the first query is still on its way. */
    starting: () => status().status === "loading" && items().length === 0,
    error: () => {
      const current = status();
      return current.status === "failed" ? current.error : undefined;
    },
    loadMore() {
      const current = query();
      if (current && status().status === "ready" && next < total()) void load(current, next);
    },
    retry() {
      const current = query();
      if (current && status().status !== "loading") void load(current, items().length ? next : 0);
    },
  };
}
