// Cuts a place into the pieces to show: plain text, matched text, and gaps in long bodies.

import type { Space } from "./json.ts";

export interface Range {
  offset: number;
  length: number;
}

export type Segment =
  | { kind: "text" | "match"; text: string; offset: number }
  | { kind: "gap"; bytes: number };

/** How much of a long place to show at its start, and around each match, in bytes. */
const START = 4000;
const AROUND = 400;

const decoder = new TextDecoder("utf-8", { ignoreBOM: true });

/** Characters that would be invisible, or that reorder the text around them. */
// oxlint-disable-next-line no-control-regex -- they are what to look for
const HIDDEN = /[\0-\x08\x0b-\x1f\x7f-\x9f\u061c\u200b-\u200f\u202a-\u202e\u2060-\u206f\ufeff]/g;

function show(bytes: Uint8Array): string {
  const visible = (char: string) => {
    const code = char.charCodeAt(0);
    return code < 0x20 ? String.fromCharCode(0x2400 + code) : "\ufffd";
  };
  return decoder.decode(bytes).replaceAll("\r\n", "\n").replace(HIDDEN, visible);
}

/** Moves a cut that is inside a character to the start of that character. */
function boundary(bytes: Uint8Array, at: number): number {
  let cut = at;
  while (cut > 0 && cut > at - 3 && (bytes[cut]! & 0xc0) === 0x80) cut -= 1;
  return cut;
}

/** The pieces of `bytes`. With `spaces`, they are laid out with other white space. */
export function segments(
  bytes: Uint8Array,
  matches: Range[],
  all = false,
  spaces: Space[] = [],
): Segment[] {
  const piece = (kind: "text" | "match", start: number, end: number): Segment => {
    return { kind, text: lay(bytes, start, end, spaces, kind === "text"), offset: start };
  };
  const size = bytes.length;
  const hits = merge(
    matches.map(({ offset, length }) => [offset, Math.min(offset + length, size)] as const),
  );
  const whole = all || size <= START + AROUND;
  const windows = whole
    ? [[0, size] as const]
    : merge([
        [0, boundary(bytes, START)] as const,
        ...hits.map(
          ([start, end]) =>
            [
              boundary(bytes, Math.max(0, start - AROUND)),
              boundary(bytes, Math.min(size, end + AROUND)),
            ] as const,
        ),
      ]);

  const found: Segment[] = [];
  let at = 0;
  let next = 0;
  for (const [start, end] of windows) {
    if (start > at) found.push({ kind: "gap", bytes: start - at });
    at = start;
    for (let hit = hits[next]; hit && hit[0] < end; hit = hits[(next += 1)]) {
      if (hit[0] > at) found.push(piece("text", at, hit[0]));
      found.push(piece("match", hit[0], hit[1]));
      at = hit[1];
    }
    if (end > at) found.push(piece("text", at, end));
    at = Math.max(at, end);
  }
  if (at < size) found.push({ kind: "gap", bytes: size - at });
  return found;
}

/** The text from `start` to `end`. `edges` says whether to add the spaces right at both. */
function lay(
  bytes: Uint8Array,
  start: number,
  end: number,
  spaces: Space[],
  edges: boolean,
): string {
  // The first space that is not before `start`.
  let index = 0;
  for (let high = spaces.length; index < high;) {
    const middle = (index + high) >> 1;
    if (spaces[middle]!.start < start) index = middle + 1;
    else high = middle;
  }
  let text = "";
  let at = start;
  for (; index < spaces.length; index += 1) {
    const space = spaces[index]!;
    if (space.start > end || (!edges && space.start === end)) break;
    if (!edges && space.start === start) continue;
    text += show(bytes.subarray(at, space.start)) + space.text;
    at = Math.min(space.end, end);
  }
  return text + show(bytes.subarray(at, end));
}

/** Joins ranges that touch or overlap. */
function merge(ranges: (readonly [number, number])[]): [number, number][] {
  const merged: [number, number][] = [];
  for (const [start, end] of ranges.toSorted((a, b) => a[0] - b[0])) {
    const last = merged.at(-1);
    if (last && start <= last[1]) last[1] = Math.max(last[1], end);
    else merged.push([start, end]);
  }
  return merged;
}
