import { cleanup, resource, type Resource, signal } from "nsh";
import * as Opt from "../std/option";
import * as Res from "../std/result";
import { errorText } from "./bridge";

export interface DebouncedSignal {
  /** The debounced value. */
  value(): string;
  /** The latest immediate value. */
  raw(): string;
  /** Updates `raw` immediately and `value` after the debounce window. */
  set(next: string): void;
  /** Updates both `raw` and `value` immediately, cancelling any pending timer. */
  setImmediate(next: string): void;
}

/** A string signal whose debounced value settles after `ms` of quiet, with automatic timer cleanup. */
export function createDebouncedSignal(initial: string, ms: number): DebouncedSignal {
  const raw = signal(initial);
  const debounced = signal(initial);
  let timer: ReturnType<typeof setTimeout> | undefined;

  cleanup(() => clearTimeout(timer));

  return {
    value: () => debounced(),
    raw: () => raw(),
    set(next: string) {
      raw.set(next);
      clearTimeout(timer);
      if (next === debounced()) return;
      timer = setTimeout(() => debounced.set(next), ms);
    },
    setImmediate(next: string) {
      clearTimeout(timer);
      raw.set(next);
      debounced.set(next);
    },
  };
}

export interface ActionRunOptions {
  /** Maps a thrown error to a user-facing notice. Defaults to `errorText`. */
  onError?: (error: unknown) => string;
  /** Whether to clear the previous notice before running. Defaults to `true`. */
  clearNotice?: boolean;
}

export interface ActionState {
  busy(): boolean;
  notice(): string;
  setNotice(text: string): void;
  disposed(): boolean;
  run<T>(fn: () => Promise<T>, opts?: ActionRunOptions): Promise<T | undefined>;
}

/**
 * Re-entrancy-locked async action helper for screens. Tracks `busy`, `notice`, and
 * component disposal via `cleanup`, ignoring overlapping triggers and post-unmount updates.
 */
export function createAction(): ActionState {
  const busy = signal(false);
  const notice = signal("");
  let isDisposed = false;

  cleanup(() => {
    isDisposed = true;
  });

  return {
    busy: () => busy(),
    notice: () => notice(),
    setNotice(text: string) {
      if (!isDisposed) notice.set(text);
    },
    disposed: () => isDisposed,
    async run<T>(fn: () => Promise<T>, opts?: ActionRunOptions): Promise<T | undefined> {
      if (busy() || isDisposed) return undefined;
      busy.set(true);
      if (opts?.clearNotice !== false) notice.set("");
      const result = await Res.tryCatchAsync(fn, (error) => error);
      if (!isDisposed) {
        busy.set(false);
        if (!result.ok) {
          notice.set(opts?.onError ? opts.onError(result.error) : errorText(result.error));
        }
      }
      return result.ok ? result.value : undefined;
    },
  };
}

/**
 * Stale-while-revalidate wrapper around `resource`: hydrates immediately from a local
 * cache loader while the network fetch runs in parallel, then swaps seamlessly to fresh data.
 */
export function createCachedResource<T, S>(
  sourceKey: () => S,
  loadCached: (() => Promise<T | null>) | undefined,
  fetchFresh: (key: S) => Promise<T>,
): Resource<T> {
  const cached = signal<T | undefined>(undefined);
  let disposed = false;
  cleanup(() => {
    disposed = true;
  });

  if (loadCached) {
    void Res.tryCatchAsync(loadCached, () => null).then((result) => {
      if (disposed || !result.ok) return;
      const present = Opt.fromNullable(result.value);
      if (present.some) cached.set(present.value);
    });
  }

  const fresh = resource(sourceKey, fetchFresh);
  const combined = (() => fresh() ?? cached()) as Resource<T>;
  Object.defineProperties(combined, {
    loading: { value: () => fresh.loading() },
    error: { value: () => (fresh() !== undefined || cached() !== undefined ? undefined : fresh.error()) },
    refetch: { value: () => fresh.refetch() },
  });
  return combined;
}
