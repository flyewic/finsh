export interface Cue {
  startMs: number;
  endMs: number;
  text: string;
}

const TIMING = /^(?:(\d+):)?(\d\d):(\d\d)[.,](\d{3})\s+-->\s+(?:(\d+):)?(\d\d):(\d\d)[.,](\d{3})/;
const ENTITIES: Record<string, string> = { amp: "&", lt: "<", gt: ">", nbsp: "\u00a0", quot: '"', lrm: "", rlm: "" };

const ms = (h: string | undefined, m: string, s: string, f: string) =>
  ((Number(h ?? 0) * 60 + Number(m)) * 60 + Number(s)) * 1000 + Number(f);

const plain = (text: string) =>
  text
    .replace(/<[^>]*>|\{\\[^}]*\}/g, "")
    .replace(/&(\w+);/g, (whole, name: string) => ENTITIES[name] ?? whole)
    .trim();

/** The cues of a WebVTT file as plain text, in start order. Styling and placement are dropped. */
export function parseVtt(file: string): Cue[] {
  const cues: Cue[] = [];
  for (const block of file.replace(/\r\n?/g, "\n").split(/\n{2,}/)) {
    const lines = block.split("\n");
    const at = lines.findIndex((line) => TIMING.test(line));
    if (at < 0) continue;
    const [, h1, m1, s1, f1, h2, m2, s2, f2] = TIMING.exec(lines[at]!)!;
    const text = plain(lines.slice(at + 1).join("\n"));
    if (text) cues.push({ startMs: ms(h1, m1!, s1!, f1!), endMs: ms(h2, m2!, s2!, f2!), text });
  }
  return cues.sort((a, b) => a.startMs - b.startMs);
}

/** What to show at `positionMs`: cues that overlap stack up. */
export const cueAt = (cues: Cue[], positionMs: number): string =>
  cues
    .filter((cue) => cue.startMs <= positionMs && positionMs < cue.endMs)
    .map((cue) => cue.text)
    .join("\n");
