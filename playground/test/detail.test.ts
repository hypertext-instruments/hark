import assert from "node:assert/strict";
import { test } from "node:test";
import type { PatternMatch } from "@hypertext-instruments/hark";
import { arrange } from "../src/lib/detail.ts";
import { otherPlace, sections } from "../src/lib/har.ts";

const entry = {
  request: { url: "https://a.example/", headers: [{ name: "Cookie", value: "id=1" }] },
  response: { content: { mimeType: "text/html", text: "one two one" } },
};

const match = (target: string, offset: number, length: number): PatternMatch => ({
  pattern: "$a",
  entry: 0,
  target,
  offset,
  length,
  text: "",
});

function detail(found: PatternMatch[], focus?: PatternMatch) {
  const others = found.flatMap(({ target }) => otherPlace(entry, target) ?? []);
  return arrange({ sections: sections(entry), others }, found, focus);
}

test("matches are marked in the place they are in", () => {
  const { ranges, others, elsewhere } = detail([
    match("response.body", 0, 3),
    match("response.body", 8, 3),
    match("request.headers[0].value", 3, 1),
    match("response.content.mimeType", 0, 4),
    match("somewhere.unknown", 0, 1),
  ]);
  const marked = [...ranges].map(([{ target }, marks]) => [target, marks.map((m) => m.offset)]);
  assert.deepEqual(marked, [
    ["response.body", [0, 8]],
    ["request.headers[0]", [11]],
    ["response.content.mimeType", [0]],
  ]);
  assert.deepEqual(
    others.map(({ target }) => target),
    ["response.content.mimeType"],
  );
  assert.deepEqual(
    elsewhere.map(({ target }) => target),
    ["somewhere.unknown"],
  );
});

test("the chosen match is found again after another scan", () => {
  const focus = match("response.body", 8, 3);
  const { focused } = detail([match("response.body", 0, 3), { ...focus }], focus);
  assert.deepEqual([focused?.place.target, focused?.offset], ["response.body", 8]);
  assert.equal(detail([match("response.body", 0, 3)], focus).focused, undefined);
});
