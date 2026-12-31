export interface Cue {
  startMs: number;
  endMs: number;
  text: string;
}

const TIMING = /^\s*(?:(\d+):)?(\d\d):(\d\d)[.,](\d{1,3})\s+-->\s+(?:(\d+):)?(\d\d):(\d\d)[.,](\d{1,3})/;
const ENTITIES: Record<string, string> = {
  amp: "&",
  lt: "<",
  gt: ">",
  nbsp: "\u00a0",
  quot: '"',
  apos: "'",
  lrm: "",
  rlm: "",
};

const ms = (h: string | undefined, m: string, s: string, f: string) =>
  ((Number(h ?? 0) * 60 + Number(m)) * 60 + Number(s)) * 1000 + Number(f.padEnd(3, "0"));

const decodeEntity = (whole: string, body: string): string => {
  if (body.startsWith("#")) {
    const hex = body[1] === "x" || body[1] === "X";
    const code = Number.parseInt(hex ? body.slice(2) : body.slice(1), hex ? 16 : 10);
    if (Number.isInteger(code) && code >= 0 && code <= 0x10ffff) {
      return String.fromCodePoint(code);
    }
    return whole;
  }
  return ENTITIES[body] ?? whole;
};

const plain = (text: string) =>
  text
    .replace(/<[^>]*>|\{\\[^}]*\}/g, "")
    .replace(/&(#x[0-9a-fA-F]+|#X[0-9a-fA-F]+|#\d+|\w+);/g, decodeEntity)
    .trim();

const prefixMaxCache = new WeakMap<Cue[], number[]>();

function computePrefixMax(cues: Cue[]): number[] {
  const maxEnd: number[] = Array.from({ length: cues.length });
  let best = -Infinity;
  for (let i = 0; i < cues.length; i++) {
    const end = cues[i]!.endMs;
    if (end > best) best = end;
    maxEnd[i] = best;
  }
  prefixMaxCache.set(cues, maxEnd);
  return maxEnd;
}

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
  cues.sort((a, b) => a.startMs - b.startMs);
  computePrefixMax(cues);
  return cues;
}

/** What to show at `positionMs`: cues that overlap stack up. */
export function cueAt(cues: Cue[], positionMs: number): string {
  if (!cues.length) return "";
  let low = 0;
  let high = cues.length;
  while (low < high) {
    const mid = (low + high) >>> 1;
    if (cues[mid]!.startMs <= positionMs) low = mid + 1;
    else high = mid;
  }
  const prefixMaxEnd = prefixMaxCache.get(cues) ?? computePrefixMax(cues);
  let result = "";
  for (let i = low - 1; i >= 0; i--) {
    if (prefixMaxEnd[i]! <= positionMs) break;
    const cue = cues[i]!;
    if (positionMs < cue.endMs) {
      result = result ? `${cue.text}\n${result}` : cue.text;
    }
  }
  return result;
}
