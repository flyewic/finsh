/** Success branch of a {@link Result}. */
export interface Ok<T> {
  readonly ok: true;
  readonly value: T;
}

/** Failure branch of a {@link Result}. */
export interface Err<E> {
  readonly ok: false;
  readonly error: E;
}

/**
 * Outcome of an operation that can fail in an expected way. Plain data: serializable across
 * `structuredClone`, JSON and framework boundaries, unlike class-based Result libraries.
 */
export type Result<T, E> = Ok<T> | Err<E>;

/** Wraps a success value. */
export const ok = <T>(value: T): Ok<T> => ({ ok: true, value });

/** Wraps an expected failure. */
export const err = <E>(error: E): Err<E> => ({ ok: false, error });

/** Type predicate for the success branch, e.g. `results.filter(isOk)`. */
export const isOk = <T, E>(result: Result<T, E>): result is Ok<T> => result.ok;

/** Type predicate for the failure branch, e.g. `results.filter(isErr)`. */
export const isErr = <T, E>(result: Result<T, E>): result is Err<E> => !result.ok;

/** Transforms the success value; failures pass through unchanged. */
export const map = <T, E, U>(result: Result<T, E>, transform: (value: T) => U): Result<U, E> =>
  result.ok ? ok(transform(result.value)) : result;

/** Transforms the failure; successes pass through unchanged. */
export const mapErr = <T, E, F>(result: Result<T, E>, transform: (error: E) => F): Result<T, F> =>
  result.ok ? result : err(transform(result.error));

/** Chains a fallible step; `next` only runs on success. */
export const andThen = <T, E, U, F>(
  result: Result<T, E>,
  next: (value: T) => Result<U, F>,
): Result<U, E | F> => (result.ok ? next(result.value) : result);

/** Recovers from a failure; `recover` only runs on failure. */
export const orElse = <T, E, F>(
  result: Result<T, E>,
  recover: (error: E) => Result<T, F>,
): Result<T, F> => (result.ok ? result : recover(result.error));

/** Collapses both branches into one value. */
export const match = <T, E, U>(
  result: Result<T, E>,
  handlers: { readonly ok: (value: T) => U; readonly err: (error: E) => U },
): U => (result.ok ? handlers.ok(result.value) : handlers.err(result.error));

/** Returns the success value or `fallback`. There is deliberately no throwing `unwrap`. */
export const unwrapOr = <T, E>(result: Result<T, E>, fallback: T): T =>
  result.ok ? result.value : fallback;

/** Succeeds with every value in order, or fails with the first failure. */
export const all = <T, E>(results: Iterable<Result<T, E>>): Result<T[], E> => {
  const values: T[] = [];
  for (const result of results) {
    if (!result.ok) {
      return result;
    }
    values.push(result.value);
  }
  return ok(values);
};

/** Runs code that may throw and maps the thrown value into a typed error. */
export const tryCatch = <T, E>(body: () => T, onError: (cause: unknown) => E): Result<T, E> => {
  try {
    return ok(body());
  } catch (cause) {
    return err(onError(cause));
  }
};

/** Async {@link tryCatch}: captures both synchronous throws and rejections of `body`. */
export const tryCatchAsync = async <T, E>(
  body: () => Promise<T>,
  onError: (cause: unknown) => E,
): Promise<Result<T, E>> => {
  try {
    return ok(await body());
  } catch (cause) {
    return err(onError(cause));
  }
};
