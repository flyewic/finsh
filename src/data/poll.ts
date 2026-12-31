import * as Res from "../std/result";

export const pause = (ms: number, signal: AbortSignal) =>
  new Promise<void>((resolve) => {
    if (signal.aborted) {
      resolve();
      return;
    }
    const onAbort = () => {
      clearTimeout(timer);
      resolve();
    };
    const timer = setTimeout(() => {
      signal.removeEventListener("abort", onAbort);
      resolve();
    }, ms);
    signal.addEventListener("abort", onAbort, { once: true });
  });

export interface PollOptions<T> {
  intervalMs: number;
  lifetimeMs: number;
  maxRetries: number;
  signal: AbortSignal;
  poll: () => Promise<T>;
  isDone: (value: T) => boolean;
  onTimeout: () => Error;
  /** Return an Error to stop polling immediately instead of counting toward retries. */
  onError?: (error: unknown) => Error | undefined;
}

/**
 * Polls `poll` every `intervalMs` until `isDone` returns true, `signal` aborts,
 * `lifetimeMs` elapses, or more than `maxRetries` consecutive errors occur.
 * Returns `undefined` if aborted.
 */
export async function pollUntil<T>(options: PollOptions<T>): Promise<T | undefined> {
  const { intervalMs, lifetimeMs, maxRetries, signal, poll, isDone, onTimeout, onError } = options;
  const deadline = Date.now() + lifetimeMs;
  let failures = 0;
  while (true) {
    await pause(intervalMs, signal);
    if (signal.aborted) return undefined;
    if (Date.now() > deadline) throw onTimeout();
    const result = await Res.tryCatchAsync(poll, (cause) => cause);
    if (result.ok) {
      failures = 0;
      if (signal.aborted) return undefined;
      if (isDone(result.value)) return result.value;
    } else {
      const fatal = onError?.(result.error);
      if (fatal) throw fatal;
      if (++failures > maxRetries) throw result.error;
    }
    if (signal.aborted) return undefined;
  }
}
