import assert from "node:assert/strict";
import { test } from "node:test";
import { deflateRawSync } from "node:zlib";
import { decodeLink, encodeLink } from "../src/lib/share.ts";

test("a link brings back the rules", async () => {
  const rules = 'rule é {\n  condition: request.url contains "+/=&#😀"\n}\n';
  const link = await encodeLink({ rules, recording: "shop" });
  assert.match(link, /^#rules=[\w-]+&recording=shop$/);
  assert.deepEqual(await decodeLink(link), { rules, recording: "shop" });
  assert.deepEqual(await decodeLink(await encodeLink({ rules: "" })), { rules: "" });
});

test("other addresses are not links, and damaged links are refused", async () => {
  assert.equal(await decodeLink(""), undefined);
  assert.equal(await decodeLink("#top"), undefined);
  await assert.rejects(decodeLink("#rules=%%%"));
  await assert.rejects(decodeLink("#rules=abcd"));
});

test("a small link cannot unpack to something huge", async () => {
  const bomb = deflateRawSync(Buffer.alloc(50_000_000)).toString("base64url");
  await assert.rejects(decodeLink(`#rules=${bomb}`), /too long/);
  await assert.rejects(encodeLink({ rules: "x".repeat(1_000_001) }), /too long/);
});
