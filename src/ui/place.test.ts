import { expect, test } from "nsh/test";
import { place } from "./place";

const room = { width: 400, height: 600 };
const list = { width: 160, height: 200 };
const below = { side: "bottom", align: "start", gap: 4 } as const;

test("a list goes under its button, or over it near the bottom", () => {
  expect(place({ x: 20, y: 100, width: 80, height: 36 }, list, room, below)).toEqual({ x: 20, y: 140, ...list });
  expect(place({ x: 20, y: 500, width: 80, height: 36 }, list, room, below)).toEqual({ x: 20, y: 296, ...list });
});

test("it stays in the window, and shrinks to the side with more room", () => {
  expect(place({ x: 350, y: 100, width: 40, height: 36 }, list, room, below).x).toBe(232);
  const long = place({ x: 20, y: 200, width: 80, height: 36 }, { width: 160, height: 900 }, room, below);
  expect(long).toEqual({ x: 20, y: 240, width: 160, height: 352 });
});

test("a hint beside the rail goes to the other side without room", () => {
  const side = { side: "right", align: "center", gap: 6 } as const;
  const tip = { width: 100, height: 28 };
  expect(place({ x: 10, y: 50, width: 40, height: 40 }, tip, room, side)).toEqual({ x: 56, y: 56, ...tip });
  expect(place({ x: 350, y: 50, width: 40, height: 40 }, tip, room, side).x).toBe(244);
});

test("left and right sides honor start, center, and end alignment", () => {
  const anchor = { x: 150, y: 100, width: 40, height: 60 };
  const tip = { width: 100, height: 20 };
  expect(place(anchor, tip, room, { side: "right", align: "start", gap: 6 })).toEqual({ x: 196, y: 100, ...tip });
  expect(place(anchor, tip, room, { side: "right", align: "center", gap: 6 })).toEqual({ x: 196, y: 120, ...tip });
  expect(place(anchor, tip, room, { side: "right", align: "end", gap: 6 })).toEqual({ x: 196, y: 140, ...tip });
  expect(place(anchor, tip, room, { side: "left", align: "start", gap: 6 })).toEqual({ x: 44, y: 100, ...tip });
  expect(place(anchor, tip, room, { side: "left", align: "end", gap: 6 })).toEqual({ x: 44, y: 140, ...tip });
});
