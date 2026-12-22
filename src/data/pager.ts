import { batch, effect, signal, untracked } from "nsh";
import { dataVersion, source } from "../store";
import type { ItemQuery, MediaItem } from "../types";

const PAGE_SIZE = 60;

export type PagerQuery = Omit<ItemQuery, "start" | "limit">;

/**
 * Pages of a library or a search, loaded as the user scrolls. A new query keeps
 * the old items until its first page arrives. Answers to an older query are dropped.
 */
export function createPager(query: () => PagerQuery | null, pageSize = PAGE_SIZE) {
  const items = signal<MediaItem[]>([]);
  const total = signal(0);
  const state = signal<"idle" | "loading" | "ready">("idle");
  const error = signal<unknown>(undefined);
  let next = 0;
  let run = 0;
  const seen = new Set<string>();
  let version = untracked(dataVersion);

  async function load(current: PagerQuery, start: number, limit = pageSize) {
    const id = ++run;
    batch(() => {
      state.set("loading");
      error.set(undefined);
    });
    try {
      const page = await source().items({ ...current, start, limit });
      if (id !== run) return;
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
        items.set(kept.length ? [...kept, ...added] : added);
        total.set(page.items.length ? page.total : next);
        state.set("ready");
      });
    } catch (cause) {
      if (id !== run) return;
      batch(() => {
        // Items of another query would contradict the filters on screen.
        if (!start) items.set([]);
        error.set(cause);
        state.set("ready");
      });
    }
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
        items.set([]);
        total.set(0);
        error.set(undefined);
        state.set("idle");
      });
    });
  });

  return {
    items: () => items(),
    total: () => total(),
    loading: () => state() === "loading",
    /** The first page of the first query is still on its way. */
    starting: () => state() === "loading" && items().length === 0,
    error: () => error(),
    loadMore() {
      const current = query();
      if (current && state() === "ready" && !error() && next < total()) void load(current, next);
    },
    retry() {
      const current = query();
      if (current && state() !== "loading") void load(current, items().length ? next : 0);
    },
  };
}
export type Pager = ReturnType<typeof createPager>;
