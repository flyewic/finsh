import { signal, Storage } from "nsh";

export interface PersistedSignal<T> {
  (): T;
  set(next: T): void;
  load(): Promise<void>;
}

/**
 * A signal backed by `Storage`. Ignores storage errors and tracks whether the user
 * changed the value before hydration finished, so a late read never clobbers a write.
 */
export function persistedSignal<T>(
  key: string,
  initial: T,
  parse: (raw: string) => T | undefined,
  serialize: (value: T) => string = String,
): PersistedSignal<T> {
  const value = signal<T>(initial);
  let dirty = false;
  let hydration: Promise<void> | undefined;

  const load = (): Promise<void> => {
    hydration ??= (async () => {
      try {
        const raw = await Storage.getItem(key);
        if (dirty || raw === null || raw === undefined) return;
        const parsed = parse(raw);
        if (parsed !== undefined) value.set(parsed);
      } catch {
        // Storage unavailable; keep the initial value.
      }
    })();
    return hydration;
  };

  const set = (next: T) => {
    dirty = true;
    value.set(next);
    Storage.setItem(key, serialize(next)).catch(() => {});
  };

  return Object.assign(() => value(), { set, load });
}
