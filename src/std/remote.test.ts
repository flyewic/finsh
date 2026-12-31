import { expect, test } from "nsh/test";
import { failedError, failedRemote, fromResult, loadingRemote, map, readyRemote, readyValue } from "./remote";
import { err, ok } from "./result";

test("Remote helpers narrow ready, loading, and failed states", () => {
  expect(readyValue(loadingRemote)).toBeUndefined();
  expect(failedError(loadingRemote)).toBeUndefined();

  const ready = readyRemote(42);
  expect(readyValue(ready)).toBe(42);
  expect(failedError(ready)).toBeUndefined();

  const failed = failedRemote("offline");
  expect(readyValue(failed)).toBeUndefined();
  expect(failedError(failed)).toBe("offline");
});

test("fromResult and map preserve loading/failed and transform ready values", () => {
  expect(fromResult(ok("hi"))).toEqual({ status: "ready", value: "hi" });
  expect(fromResult(err("boom"))).toEqual({ status: "failed", error: "boom" });
  expect(map(readyRemote(3), (n) => n * 2)).toEqual({ status: "ready", value: 6 });
  expect(map(loadingRemote, (n: number) => n * 2)).toBe(loadingRemote);
  expect(map(failedRemote("nope"), (n: number) => n * 2)).toEqual({ status: "failed", error: "nope" });
});
