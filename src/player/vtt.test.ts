import { expect, test } from "nsh/test";
import { cueAt, parseVtt } from "./vtt";

const FILE = `WEBVTT - Example

NOTE a comment

1
00:00:01.000 --> 00:00:04.000 line:80%
<v Ada>Fish &amp; <i>chips</i></v>
for two

01:00:00.500 --> 01:00:02.000
An hour in

00:03.000 --> 00:05.000
Overlap
`;

test("reads cues with and without hours, ids and markup", () => {
  expect(parseVtt(FILE.replace(/\n/g, "\r\n"))).toEqual([
    { startMs: 1000, endMs: 4000, text: "Fish & chips\nfor two" },
    { startMs: 3000, endMs: 5000, text: "Overlap" },
    { startMs: 3_600_500, endMs: 3_602_000, text: "An hour in" },
  ]);
});

test("shows every cue that covers the position", () => {
  const cues = parseVtt(FILE);
  expect(cueAt(cues, 999)).toBe("");
  expect(cueAt(cues, 3500)).toBe("Fish & chips\nfor two\nOverlap");
  expect(cueAt(cues, 4000)).toBe("Overlap");
});
