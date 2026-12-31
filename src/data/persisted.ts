import { signal, Storage } from "nsh";
import * as Opt from "../std/option";
import * as Res from "../std/result";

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
    hydration ??= Res.tryCatchAsync(
      () => Storage.getItem(key),
      () => null,
    ).then((result) => {
      if (dirty || !result.ok) return;
      const stored = Opt.fromNullable(result.value);
      if (!stored.some) return;
      const parsed = Res.tryCatch(
        () => parse(stored.value),
        () => undefined,
      );
      if (parsed.ok && parsed.value !== undefined) value.set(parsed.value);
    });
    return hydration;
  };

  const set = (next: T) => {
    dirty = true;
    value.set(next);
    Storage.setItem(key, serialize(next)).catch(() => {});
  };

  return Object.assign(() => value(), { set, load });
}
