import { expect, test } from "nsh/test";
import { all, andThen, err, ok, orElse, tryCatch, tryCatchAsync } from "./result";

test("andThen skips the next step when the result is a failure", () => {
  let calls = 0;
  const result = andThen(err("offline"), (value: number) => {
    calls += 1;
    return ok(value * 2);
  });
  expect(result).toEqual(err("offline"));
  expect(calls).toBe(0);
});

test("orElse replaces the failure with the recovered result", () => {
  expect(orElse(err("cached"), () => ok(21))).toEqual(ok(21));
});

test("all fails with the first failure and stops reading the iterable", () => {
  let pulled = 0;
  function* results() {
    pulled += 1;
    yield ok(1);
    pulled += 1;
    yield err("first");
    pulled += 1;
    yield err("second");
  }
  expect(all(results())).toEqual(err("first"));
  expect(pulled).toBe(2);
});

test("all collects every value in order when all results succeed", () => {
  expect(all([ok(1), ok(2), ok(3)])).toEqual(ok([1, 2, 3]));
});

test("tryCatch maps a thrown value into a typed error", () => {
  const result = tryCatch(
    (): unknown => JSON.parse("{"),
    () => "invalid_json",
  );
  expect(result).toEqual(err("invalid_json"));
});

test("tryCatchAsync maps rejections and synchronous throws into typed errors", async () => {
  const rejected = await tryCatchAsync(
    async () => {
      await Promise.resolve();
      throw new Error("socket closed");
    },
    (cause) => (cause instanceof Error ? cause.message : "unknown"),
  );
  expect(rejected).toEqual(err("socket closed"));

  const syncThrow = await tryCatchAsync(
    () => {
      throw new Error("bad config");
    },
    (cause) => (cause instanceof Error ? cause.message : "unknown"),
  );
  expect(syncThrow).toEqual(err("bad config"));
});
