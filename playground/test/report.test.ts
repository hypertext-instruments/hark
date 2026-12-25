import assert from "node:assert/strict";
import { test } from "node:test";
import { trim } from "../src/lib/report.ts";
import { compile } from "./hark.ts";

test("places are left out after a number of them, and counted", () => {
  const har = { log: { entries: [{ request: { url: "aaa" } }, { request: { url: "aa" } }] } };
  const rules = compile('rule r { patterns: $a = "a" in request.url condition: $a }');
  const report = rules.scan(JSON.stringify(har));
  const count = (max: number) => {
    const { report: kept, left } = trim(report, max);
    return [...kept.matches.map(({ matches }) => matches.length), left];
  };
  assert.deepEqual(count(5), [3, 2, 0]);
  assert.deepEqual(count(4), [3, 1, 1]);
  assert.deepEqual(count(0), [0, 0, 5]);
  assert.equal(report.matches[0]!.matches.length, 3);
});
