import { expect, test } from "nsh/test";
import { nearest } from "./focus";

const box = (x: number, y: number, width = 100, height = 100) => ({ x, y, width, height });

test("arrows stay in their row sideways and take the next row up or down", () => {
  const from = box(200, 200);
  const boxes = [box(0, 200), box(100, 200), box(300, 200), box(210, 60), box(600, 320), box(200, 500)];
  expect(nearest(from, boxes, "left")).toBe(1);
  expect(nearest(from, boxes, "right")).toBe(2);
  expect(nearest(from, boxes, "up")).toBe(3);
  expect(nearest(from, boxes, "down")).toBe(4);
});

test("arrows stop at the edge", () => {
  expect(nearest(box(0, 0), [box(200, 0)], "left")).toBe(-1);
  expect(nearest(box(0, 0), [box(200, 0)], "down")).toBe(-1);
});
