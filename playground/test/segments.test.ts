import assert from "node:assert/strict";
import { test } from "node:test";
import { type Segment, segments } from "../src/lib/segments.ts";

const encode = (text: string) => new TextEncoder().encode(text);
const brief = (found: Segment[]) =>
  found.map((part) => (part.kind === "gap" ? part.bytes : [part.kind, part.text]));

test("a match is set apart, also between characters of more than one byte", () => {
  assert.deepEqual(brief(segments(encode("é needle é"), [{ offset: 3, length: 6 }])), [
    ["text", "é "],
    ["match", "needle"],
    ["text", " é"],
  ]);
});

test("matches that overlap are joined, in any order", () => {
  const ranges = [
    { offset: 4, length: 2 },
    { offset: 0, length: 2 },
    { offset: 1, length: 2 },
  ];
  assert.deepEqual(brief(segments(encode("abcdef"), ranges)), [
    ["match", "abc"],
    ["text", "d"],
    ["match", "ef"],
  ]);
});

test("a match without a length, or past the end, is harmless", () => {
  assert.deepEqual(brief(segments(encode("ab"), [{ offset: 1, length: 0 }])), [
    ["text", "a"],
    ["match", ""],
    ["text", "b"],
  ]);
  assert.deepEqual(brief(segments(encode("ab"), [{ offset: 9, length: 3 }])), [["text", "ab"]]);
  assert.deepEqual(segments(encode(""), []), []);
});

test("a long place shows its start and the surroundings of matches", () => {
  const bytes = encode("é".repeat(50_000));
  const match = { offset: 60_000, length: 4 };
  const found = segments(bytes, [match]);
  assert.deepEqual(
    found.map(({ kind }) => kind),
    ["text", "gap", "text", "match", "text", "gap"],
  );
  assert.ok(found.every((part) => part.kind === "gap" || /^é+$/.test(part.text)));
  const whole = segments(bytes, [match], true);
  assert.deepEqual(
    whole.map(({ kind }) => kind),
    ["text", "match", "text"],
  );
  const count = whole.reduce((sum, part) => sum + (part.kind === "gap" ? 0 : part.text.length), 0);
  assert.equal(count, 50_000);
});

test("characters that hide or reorder text are visible", () => {
  assert.deepEqual(brief(segments(encode("a\0\u202eb\r\nc"), [])), [["text", "a\u2400\ufffdb\nc"]]);
});
