// Writes JSON for people to read.

export interface Token {
  kind: "key" | "string" | "number" | "plain";
  text: string;
}

const kindOf = (value: unknown): Token["kind"] => (typeof value === "string" ? "string" : "number");

const isPlain = (value: unknown) => typeof value !== "object" || value === null;

/** `value` with an indentation of two. A list of plain values stays on one line. */
export function prettyJson(value: unknown): Token[] {
  const tokens: Token[] = [];
  const add = (kind: Token["kind"], text: string) => tokens.push({ kind, text });

  function write(value: unknown, indent: string): void {
    if (isPlain(value)) {
      add(kindOf(value), JSON.stringify(value));
      return;
    }
    const list = Array.isArray(value);
    if (list && value.length > 0 && value.every(isPlain)) {
      // One piece, since the list can have thousands of numbers.
      add("plain", "[");
      add(kindOf(value[0]), value.map((item) => JSON.stringify(item)).join(", "));
      add("plain", "]");
      return;
    }
    const [open, close] = list ? "[]" : "{}";
    const items = Object.entries(value as object).filter(([, item]) => item !== undefined);
    if (items.length === 0) {
      add("plain", `${open}${close}`);
      return;
    }
    const inner = `${indent}  `;
    items.forEach(([key, item], at) => {
      add("plain", `${at === 0 ? open : ","}\n${inner}`);
      if (!list) {
        add("key", JSON.stringify(key));
        add("plain", ": ");
      }
      write(item, inner);
    });
    add("plain", `\n${indent}${close}`);
  }

  write(value, "");
  return tokens;
}

/** White space to show in place of the bytes from `start` to `end`, which can be none. */
export interface Space {
  start: number;
  end: number;
  text: string;
}

/** Longer text than this, in bytes, stays as it is. */
const MAX_JSON = 2_000_000;
/** Deeper levels than this are not indented further. */
const MAX_DEPTH = 40;

const code = (char: string) => char.charCodeAt(0);
const [QUOTE, BACKSLASH, COMMA, COLON] = [code('"'), code("\\"), code(","), code(":")];
const OPEN = new Set([code("{"), code("[")]);
const CLOSE = new Set([code("}"), code("]")]);
const BLANK = new Set([0x20, 0x09, 0x0a, 0x0d]);
const PUNCTUATION = new Set([COMMA, COLON, ...OPEN, ...CLOSE]);

function skipBlank(bytes: Uint8Array, at: number): number {
  let next = at;
  while (BLANK.has(bytes[next]!)) next += 1;
  return next;
}

/** The end of the string or the plain value at `at`. */
function skipValue(bytes: Uint8Array, at: number): number {
  let next = at + 1;
  if (bytes[at] === QUOTE) {
    while (bytes[next] !== QUOTE) next += bytes[next] === BACKSLASH ? 2 : 1;
    return next + 1;
  }
  while (next < bytes.length && !BLANK.has(bytes[next]!) && !PUNCTUATION.has(bytes[next]!)) {
    next += 1;
  }
  return next;
}

/**
 * The white space that makes JSON readable, in order. Nothing else changes, so each byte that is
 * not white space keeps its place. Returns nothing if `bytes` are not an object or a list.
 */
export function jsonSpaces(bytes: Uint8Array): Space[] | undefined {
  const start = bytes[0] === 0xef ? 3 : 0;
  if (bytes.length > MAX_JSON || !OPEN.has(bytes[skipBlank(bytes, start)]!)) return undefined;
  try {
    JSON.parse(new TextDecoder().decode(bytes));
  } catch {
    return undefined;
  }

  const spaces: Space[] = [];
  // For each open object and list: its first space, and whether it is a list of plain values.
  const levels: { first: number; flat: boolean }[] = [];
  const line = (depth: number) => `\n${"  ".repeat(Math.min(depth, MAX_DEPTH))}`;
  let before: number | undefined;
  let at = start;
  while (at < bytes.length) {
    const next = skipBlank(bytes, at);
    if (next === bytes.length) break;
    const byte = bytes[next]!;
    const level = levels.at(-1);
    let text = "";
    if (CLOSE.has(byte)) {
      levels.pop();
      if (level?.flat) {
        for (let index = level.first; index < spaces.length; index += 1) {
          const space = spaces[index]!;
          if (space.text) space.text = index === level.first ? "" : " ";
        }
      } else if (!OPEN.has(before!)) {
        text = line(levels.length);
      }
    } else if (before === COLON) {
      text = " ";
    } else if (before === COMMA || (before !== undefined && OPEN.has(before))) {
      text = line(levels.length);
    }
    if (text || next > at) spaces.push({ start: at, end: next, text });
    if (OPEN.has(byte)) {
      if (level) level.flat = false;
      levels.push({ first: spaces.length, flat: byte === code("[") });
    }
    before = byte;
    at = PUNCTUATION.has(byte) ? next + 1 : skipValue(bytes, next);
  }
  return spaces;
}
