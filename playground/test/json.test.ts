import assert from "node:assert/strict";
import { test } from "node:test";
import { jsonSpaces, prettyJson } from "../src/lib/json.ts";
import { type Range, segments } from "../src/lib/segments.ts";

const text = (value: unknown) =>
  prettyJson(value)
    .map((token) => token.text)
    .join("");

test("JSON is indented, with short lists on one line", () => {
  const value = { rule: "a", entries: [1, 2], matches: [{ offset: 3 }], tags: [], page: undefined };
  assert.equal(
    text(value),
    `{
  "rule": "a",
  "entries": [1, 2],
  "matches": [
    {
      "offset": 3
    }
  ],
  "tags": []
}`,
  );
});

test("the text is still the same JSON", () => {
  const value = { 'a"b': ["x\n", null, true, 1.5], c: { d: [[1], {}], e: "<b>\u2028" }, f: null };
  assert.deepEqual(JSON.parse(text(value)), value);
});

const bytes = (text: string) => new TextEncoder().encode(text);

/** The text as the page shows it, with the matches in `<>`. */
function laidOut(text: string, matches: Range[] = []): string {
  const pieces = segments(bytes(text), matches, true, jsonSpaces(bytes(text)));
  return pieces
    .map((piece) => {
      if (piece.kind === "gap") return "…";
      return piece.kind === "match" ? `<${piece.text}>` : piece.text;
    })
    .join("");
}

test("recorded JSON is laid out like a report", () => {
  const value = { a: 'x, {y}: \\" é', b: [1, true], c: [{ d: null }, []], e: {}, f: [[2], 3] };
  const pretty = text(value);
  assert.equal(laidOut(JSON.stringify(value)), pretty);
  assert.equal(laidOut(JSON.stringify(value, null, "\t")), pretty);
  assert.equal(
    laidOut(`\ufeff ${JSON.stringify(value)}\n`)
      .replace("\ufffd", "")
      .trim(),
    pretty,
  );
});

test("only white space changes", () => {
  const recorded = '{"n":1.0e5,"n":12345678901234567890,"s":"\\u0041  b","l":[ 1 ,2 ]}';
  assert.equal(laidOut(recorded).replace(/\s/g, ""), recorded.replace(/\s/g, ""));
});

test("a match stays marked in the new layout", () => {
  const recorded = '{"id":7,"key":"AKIA","l":[1,2]}';
  const at = (part: string) => ({ offset: recorded.indexOf(part), length: part.length });
  assert.equal(
    laidOut(recorded, [at("AKIA"), at('"id":7')]),
    '{\n  <"id": 7>,\n  "key": "<AKIA>",\n  "l": [1, 2]\n}',
  );
  assert.equal(
    laidOut(recorded, [at('7,"key"')]).split("<")[1],
    '7,\n  "key">: "AKIA",\n  "l": [1, 2]\n}',
  );
});

test("other text stays as it is", () => {
  for (const text of ["", "1", '"a"', "{a: 1}", "[1", "<b>", '{"a":1} x']) {
    assert.equal(jsonSpaces(bytes(text)), undefined, text);
  }
  const deep = "[".repeat(100_000) + "]".repeat(100_000);
  assert.ok(laidOut(deep).length < 20_000_000);
});
