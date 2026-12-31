import { err, ok, type Result } from "./result";

/** Present branch of an {@link Option}. */
export interface Some<T> {
  readonly some: true;
  readonly value: T;
}

/** Absent branch of an {@link Option}. */
export interface None {
  readonly some: false;
}

/**
 * A value that may be absent. Plain data: serializable across `structuredClone`,
 * JSON and framework boundaries.
 */
export type Option<T> = Some<T> | None;

/** Wraps a present value. */
export const some = <T>(value: T): Some<T> => ({ some: true, value });

/** The absent value. */
export const none: None = { some: false };

/** Type predicate for the present branch. */
export const isSome = <T>(option: Option<T>): option is Some<T> => option.some;

/** Type predicate for the absent branch. */
export const isNone = <T>(option: Option<T>): option is None => !option.some;

/** Converts a nullable wire value. Only `null` and `undefined` become `None`; `0` and `""` stay present. */
export const fromNullable = <T>(value: T | null | undefined): Option<T> =>
  value === null || value === undefined ? none : some(value);

/** Converts back to the wire representation of an absent value (`null`, as serde emits). */
export const toNullable = <T>(option: Option<T>): T | null => (option.some ? option.value : null);

/** Transforms the present value. */
export const map = <T, U>(option: Option<T>, transform: (value: T) => U): Option<U> =>
  option.some ? some(transform(option.value)) : none;

/** Chains a step that may itself produce nothing; `next` only runs when present. */
export const andThen = <T, U>(option: Option<T>, next: (value: T) => Option<U>): Option<U> =>
  option.some ? next(option.value) : none;

/** Keeps the value only when it satisfies `predicate`. */
export const filter = <T>(option: Option<T>, predicate: (value: T) => boolean): Option<T> =>
  option.some && predicate(option.value) ? option : none;

/** Falls back to another option; `fallback` only runs when absent. */
export const orElse = <T>(option: Option<T>, fallback: () => Option<T>): Option<T> =>
  option.some ? option : fallback();

/** Returns the present value or `fallback`. There is deliberately no throwing `unwrap`. */
export const unwrapOr = <T>(option: Option<T>, fallback: T): T =>
  option.some ? option.value : fallback;

/** Collapses both branches into one value. */
export const match = <T, U>(
  option: Option<T>,
  handlers: { readonly some: (value: T) => U; readonly none: () => U },
): U => (option.some ? handlers.some(option.value) : handlers.none());

/** Turns absence into a typed failure. */
export const okOr = <T, E>(option: Option<T>, error: () => E): Result<T, E> =>
  option.some ? ok(option.value) : err(error());

/** Drops the failure detail of a result. */
export const fromResult = <T, E>(result: Result<T, E>): Option<T> =>
  result.ok ? some(result.value) : none;
