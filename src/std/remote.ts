import type { Result } from "./result";

/** Outcome of an async fetch: loading, ready with a value, or failed with an error. */
export type Remote<T, E = string> =
  | { readonly status: "loading" }
  | { readonly status: "ready"; readonly value: T }
  | { readonly status: "failed"; readonly error: E };

/** Shared initial {@link Remote}, before the first response arrives. */
export const loadingRemote: Remote<never, never> = { status: "loading" };

/** Wraps a loaded value in a ready {@link Remote}. */
export const readyRemote = <T>(value: T): Remote<T, never> => ({ status: "ready", value });

/** Wraps an error in a failed {@link Remote}. */
export const failedRemote = <E>(error: E): Remote<never, E> => ({ status: "failed", error });

/** Converts a settled {@link Result} into a {@link Remote}. */
export const fromResult = <T, E>(result: Result<T, E>): Remote<T, E> =>
  result.ok ? readyRemote(result.value) : failedRemote(result.error);

/** The ready value of a {@link Remote}, or `undefined` while loading or failed. */
export const readyValue = <T, E>(remote: Remote<T, E>): T | undefined =>
  remote.status === "ready" ? remote.value : undefined;

/** The failure of a {@link Remote}, or `undefined` while loading or ready. */
export const failedError = <T, E>(remote: Remote<T, E>): E | undefined =>
  remote.status === "failed" ? remote.error : undefined;

/** Transforms the ready value; loading and failed states pass through unchanged. */
export const map = <T, U, E>(remote: Remote<T, E>, transform: (value: T) => U): Remote<U, E> =>
  remote.status === "ready" ? readyRemote(transform(remote.value)) : remote;
