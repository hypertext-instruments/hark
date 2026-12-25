import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { type Compiled, compile } from "./hark.ts";
import { recipes } from "../src/lib/cookbook.ts";
import { type Place, locate, otherPlace, parseEntries, sections } from "../src/lib/har.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url));
const bytes = (text: string): ArrayBuffer => new TextEncoder().encode(text).buffer;

/** What the page would highlight for each match, next to what the scanner found. */
function highlighted(
  har: Uint8Array,
  rules: Compiled,
): [target: string, shown: string, text: string][] {
  const entries = parseEntries(Uint8Array.from(har).buffer);
  return rules.scan(har).matches.flatMap(({ matches }) =>
    matches.map(({ entry, target, offset, length, text, textEncoding }) => {
      const usual = sections(entries[entry]!).flatMap(({ places }): Place[] => places);
      const other = otherPlace(entries[entry]!, target);
      const at =
        locate(usual, { target, offset }) ?? locate(other ? [other] : [], { target, offset });
      if (!at) return [target, "", text];
      const found = Buffer.from(at.place.bytes.subarray(at.offset, at.offset + length));
      return [target, found.toString(textEncoding ?? "utf8"), text];
    }),
  );
}

test("matches are shown where the scanner found them", () => {
  const body = Buffer.from("un café needle", "latin1").toString("base64");
  const har = {
    log: {
      entries: [
        {
          comment: "",
          request: {
            method: "POST",
            url: "https://user@needle.example:81/é/needle?q=needle%20é#needle",
            headers: [{ name: ":path", value: "é: needle" }],
            cookies: [{ name: "c", value: "needle" }],
            queryString: [{ name: "q", value: "needle" }],
            postData: { params: [{ name: "p é", value: "~needle (1)" }] },
          },
          response: {
            headers: [{ name: "X", value: "needle" }],
            content: { mimeType: "needle; charset=ISO-8859-1", text: body, encoding: "base64" },
          },
          _webSocketMessages: [
            { type: "send", opcode: 1, data: "é needle" },
            {
              type: "receive",
              opcode: 2,
              data: Buffer.from("\0\xffneedle", "latin1").toString("base64"),
            },
          ],
        },
      ],
    },
  };
  const targets = [
    "entry",
    'request.headers[":path"]',
    'request.cookies["c"]',
    "request.cookies",
    "request.queryString",
    'request.postData.params["p é"]',
    "request.url.host",
    "request.url.path",
    "request.url.query",
    "request.url.fragment",
    "response.content.mimeType",
  ];
  const rules = compile(
    `rule r { patterns: $a = "needle" in ${targets.join(", ")} condition: $a }`,
  );
  const found = highlighted(Buffer.from(JSON.stringify(har)), rules);
  assert.equal(new Set(found.map(([target]) => target)).size, 17);
  for (const [target, shown, text] of found) assert.equal(shown, text, target);
});

test("the matches of the cookbook are shown where the scanner found them", () => {
  const har = read("book/src/examples/cookbook.har");
  let count = 0;
  for (const page of ["attacks", "errors", "headers", "malicious", "secrets", "speed"]) {
    const rules = recipes(read(`book/src/cookbook/${page}.md`).toString());
    // What a rule hides cannot be compared.
    const open = compile(rules.replaceAll(/ redact\b/g, ""));
    for (const [target, shown, text] of highlighted(har, open)) {
      assert.equal(shown, text, `${page}: ${target}`);
      count += 1;
    }
  }
  assert.ok(count > 10);
});

test("the examples compile, and each finds something", () => {
  const scan = (rules: string, har: string) =>
    compile(rules).scan(read(`book/src/examples/${har}`)).matches.length;
  for (const page of ["attacks", "errors", "headers", "malicious", "secrets", "speed"]) {
    const rules = recipes(read(`book/src/cookbook/${page}.md`).toString());
    assert.ok(scan(rules, "cookbook.har") >= 3, page);
  }
  for (const name of ["first", "token"]) {
    assert.ok(scan(read(`book/src/examples/${name}.hark`).toString(), "shop.har") > 0, name);
  }
});

test("other files are refused", () => {
  assert.throws(() => parseEntries(bytes("<html>")), /not a HAR file/);
  assert.throws(() => parseEntries(bytes("{}")), /no `log.entries`/);
  assert.throws(() => parseEntries(bytes("null")), /no `log.entries`/);
  assert.equal(parseEntries(bytes('\ufeff{"log": {"entries": [null]}}')).length, 1);
});

test("a damaged entry has no places, and does not throw", () => {
  const odd = { request: { url: 1, headers: [null, { name: 2 }] }, response: "x" };
  assert.deepEqual(
    sections(odd).map(({ title }) => title),
    ["URL", "Request headers"],
  );
  assert.equal(otherPlace(odd, "request.cookies[4]"), undefined);
  assert.equal(otherPlace(odd, "constructor.name"), undefined);
});
