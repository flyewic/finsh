import { expect, test } from "nsh/test";
import { thumbAt } from "./trickplay";

const trickplay = { mediaSourceId: "m", width: 320, height: 180, columns: 10, rows: 10, count: 250, intervalMs: 10_000 };

test("a moment maps to its sheet, row and column", () => {
  expect(thumbAt(trickplay, 0)).toEqual({ sheet: 0, column: 0, row: 0 });
  expect(thumbAt(trickplay, 129_999)).toEqual({ sheet: 0, column: 2, row: 1 });
  expect(thumbAt(trickplay, 1_000_000)).toEqual({ sheet: 1, column: 0, row: 0 });
});

test("past the last picture it stays on it, and without pictures there is none", () => {
  expect(thumbAt(trickplay, 99_999_999)).toEqual({ sheet: 2, column: 9, row: 4 });
  expect(thumbAt({ ...trickplay, count: 0 }, 0)).toBe(undefined);
  expect(thumbAt({ ...trickplay, intervalMs: 0 }, 0)).toBe(undefined);
});
