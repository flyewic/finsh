import { expect, test } from "nsh/test";
import { andThen, filter, fromNullable, none, okOr, some, toNullable } from "./option";
import { err, ok } from "./result";

test("fromNullable keeps falsy non-nullish values and maps null/undefined to none", () => {
  expect(fromNullable(0)).toEqual(some(0));
  expect(fromNullable("")).toEqual(some(""));
  expect(fromNullable(false)).toEqual(some(false));
  expect(fromNullable(null)).toEqual(none);
  expect(fromNullable(undefined)).toEqual(none);
});

test("toNullable emits null for none to match serde wire format", () => {
  expect(toNullable(none)).toBeNull();
  expect(toNullable(some(21))).toBe(21);
});

test("andThen skips the next step when the option is none", () => {
  let calls = 0;
  const result = andThen(none, () => {
    calls += 1;
    return some(1);
  });
  expect(result).toEqual(none);
  expect(calls).toBe(0);
});

test("filter drops values failing the predicate", () => {
  expect(filter(some(17), (celsius) => celsius > 18)).toEqual(none);
  expect(filter(some(21), (celsius) => celsius > 18)).toEqual(some(21));
});

test("okOr turns none into a typed failure and some into ok", () => {
  expect(okOr(none, () => "not_found")).toEqual(err("not_found"));
  expect(okOr(some("lamp"), () => "not_found")).toEqual(ok("lamp"));
});
