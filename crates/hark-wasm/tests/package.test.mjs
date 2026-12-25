// Tests the package that wasm-pack makes, as its users see it. docs/development.md has the
// command that builds it.

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { cpSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { compile, format, initSync } from "../pkg/hark.js";

const root = new URL("../../../", import.meta.url);
const read = (path) => readFileSync(new URL(path, root));

initSync({ module: read("crates/hark-wasm/pkg/hark_bg.wasm") });

const har = JSON.stringify({
  log: {
    entries: [
      { request: { url: "https://a.example/?k=secret" }, response: { status: 200 } },
      { response: { content: { text: "%", encoding: "base64" } } },
    ],
  },
});

test("the conformance suite", () => {
  for (const level of ["level1", "level2"]) {
    for (const name of readdirSync(new URL(`conformance/${level}/`, root))) {
      const path = `conformance/${level}/${name}`;
      const lines = read(`${path}/expected.jsonl`).toString().split("\n").filter(Boolean);
      const rules = compile(read(`${path}/rule.hark`).toString());
      const report = rules.scan(read(`${path}/input.har`));
      assert.deepEqual(report.matches, lines.map((line) => JSON.parse(line)), path);
      assert.deepEqual(report.errors, []);
      rules.free();
    }
  }
});

test("a HAR file can be text or bytes", () => {
  const rules = compile('rule r { condition: request.url contains "secret" }');
  const bytes = new TextEncoder().encode(har);
  for (const source of [har, bytes, bytes.buffer]) {
    const report = rules.scan(source);
    assert.deepEqual(report.matches.map((match) => match.rule), ["r"]);
    assert.deepEqual(report.warnings, [
      { entry: 1, message: "response body is not valid Base64" },
    ]);
  }
  assert.throws(() => rules.scan(JSON.parse(har)), TypeError);
  assert.throws(() => rules.scan("{}"), /`log.entries` is missing/);
});

test("options", () => {
  const rules = compile(`
    external list HOSTS
    external number LEAST = 500
    rule r {
      patterns: $a = "secret"
      condition: $a and request.url.host in HOSTS and response.status >= LEAST
    }`);
  assert.deepEqual(rules.names, ["r"]);
  assert.deepEqual(rules.externals, [
    { name: "HOSTS", type: "list" },
    { name: "LEAST", type: "number" },
  ]);
  assert.deepEqual(rules.scan(har).matches, []);
  const externals = { HOSTS: ["a.example"], LEAST: 200 };
  const [match] = rules.scan(har, { externals, redactAll: true }).matches;
  assert.equal(match.matches[0].text, "sha256:2bb80d537b1da3e3");

  const { matches, errors } = rules.scan(har, { limits: { steps: 1 } });
  assert.deepEqual(matches, []);
  assert.deepEqual(errors[0], {
    rule: "r",
    scope: "entry",
    item: 0,
    limit: "steps",
    message: "rule `r` on entry 0: the rule took more steps than the limit",
  });

  for (const options of [
    { redact: true },
    { limits: { steps: -1 } },
    { externals: { NOPE: 1 } },
    { externals: { LEAST: "1" } },
    { externals: { HOSTS: [["a"]] } },
    { externals: { HOSTS: { a: 1 } } },
  ]) {
    assert.throws(() => rules.scan(har, options), TypeError, JSON.stringify(options));
  }
});

test("errors and warnings say where they are", () => {
  let error;
  try {
    compile("rule r {\n  condition: respons.status == 200\n}", { name: "a.hark" });
  } catch (thrown) {
    error = thrown;
  }
  assert.ok(error instanceof Error);
  assert.equal(error.name, "RuleErrors");
  const { text, ...diagnostic } = error.diagnostics[0];
  assert.deepEqual(diagnostic, {
    severity: "error",
    message: "unknown name `respons`",
    help: "did you mean `response`?",
    file: "a.hark",
    line: 2,
    column: 14,
    endLine: 2,
    endColumn: 21,
  });
  assert.equal(error.message, text);
  assert.match(text, /^a\.hark:2:14: error: /);

  const { warnings } = compile('rule r { patterns: $a = "a" condition: true }');
  assert.equal(warnings[0].message, "pattern `$a` is not used");
});

test("includes are asked for", () => {
  const files = { "lib/a.hark": 'include "./b.hark"', "lib/b.hark": "rule b { condition: true }" };
  const main = 'include "lib/a.hark" rule m { condition: b }';
  assert.deepEqual(compile(main, { include: (path) => files[path] }).names, ["b", "m"]);
  const failing = (include) => () => compile(main, { include });
  assert.throws(failing(undefined), /no `include` option was given/);
  assert.throws(failing(() => null), /there is no such file/);
  assert.throws(failing(async () => ""), /did not return a string/);
  assert.throws(failing(() => { throw new Error("offline"); }), /offline/);
  assert.throws(failing("lib"), TypeError);
});

test("format", () => {
  assert.equal(format("rule r{\ncondition:\ntrue\n}"), "rule r {\n  condition:\n    true\n}\n");
  assert.throws(() => format("rule"), { name: "RuleErrors" });
});

// A `js,node` block of the book is a whole program, and a `js,run` block follows this. The next
// block has what it prints. The other `js` blocks are for a browser, and are not checked.
const setup = `
import { readFileSync } from "node:fs";
import { compile, format, initSync } from "@hypertext-instruments/hark";
const wasm = import.meta.resolve("@hypertext-instruments/hark/hark_bg.wasm");
initSync({ module: readFileSync(new URL(wasm)) });
const har = readFileSync("capture.har");
`;

test("the examples in the book", () => {
  const page = read("book/src/embedding/javascript.md").toString();
  const pattern = /```js,(node|run)\n(.*?)```.*?```text\n(.*?)```/gs;
  const examples = [...page.matchAll(pattern)];
  assert.equal(examples.length, page.split("```js,").length - 1);

  const folder = mkdtempSync(join(tmpdir(), "hark-book-"));
  try {
    const { name } = JSON.parse(read("crates/hark-wasm/pkg/package.json"));
    const installed = join(folder, "node_modules", name);
    cpSync(fileURLToPath(new URL("../pkg", import.meta.url)), installed, { recursive: true });
    writeFileSync(join(folder, "capture.har"), read("book/src/examples/shop.har"));
    for (const [, kind, code, expected] of examples) {
      writeFileSync(join(folder, "example.mjs"), (kind === "run" ? setup : "") + code);
      const options = { cwd: folder, encoding: "utf8" };
      const { stdout, stderr } = spawnSync(process.execPath, ["example.mjs"], options);
      assert.equal(stderr, "", code);
      assert.equal(stdout.trimEnd(), expected.trimEnd(), code);
    }
  } finally {
    rmSync(folder, { recursive: true });
  }
});
