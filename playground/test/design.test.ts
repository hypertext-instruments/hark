// The rules of the design that no compiler checks. See src/styles/globals.css.

import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { test } from "node:test";

const src = new URL("../src/", import.meta.url);
const read = (path: string) => readFileSync(new URL(path, src)).toString();

const files = readdirSync(src, { recursive: true, encoding: "utf8" });
const sources = files.filter((path) => /\.tsx?$/.test(path));

const colors = new Map(
  [...read("styles/globals.css").matchAll(/--color-([\w-]+): (#[\da-f]{6});/g)].map(
    ([, name, color]) => [name!, color!] as const,
  ),
);

function luminance(color: string): number {
  const [r, g, b] = [1, 3, 5].map((at) => {
    const part = Number.parseInt(color.slice(at, at + 2), 16) / 255;
    return part <= 0.04045 ? part / 12.92 : ((part + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r! + 0.7152 * g! + 0.0722 * b!;
}

function contrast(one: string, other: string): number {
  const [light, dark] = [luminance(one), luminance(other)].toSorted((a, b) => b - a);
  return (light! + 0.05) / (dark! + 0.05);
}

test("text is readable on every surface", () => {
  const surfaces = ["well", "panel", "panel-2"];
  const others = ["void", "raised", "hover", "select", "line", "line-soft", "focus"];
  const texts = [...colors.keys()].filter((name) => ![...surfaces, ...others].includes(name));
  assert.ok(texts.includes("ink") && texts.includes("code-keyword"));
  for (const text of texts) {
    for (const surface of surfaces) {
      const ratio = contrast(colors.get(text)!, colors.get(surface)!);
      // `ink-4` is not for text.
      assert.ok(ratio >= (text === "ink-4" ? 3 : 4.5), `${text} on ${surface}: ${ratio}`);
    }
  }
});

test("the page never makes HTML from text", () => {
  for (const path of sources) {
    assert.doesNotMatch(read(path), /innerHTML|outerHTML|insertAdjacentHTML|document\.write/, path);
  }
});

test("the components keep to the design", () => {
  const components = sources.filter((path) => path.endsWith(".tsx"));
  assert.ok(components.length > 10);
  for (const path of components) {
    const text = read(path);
    assert.doesNotMatch(text, /\brounded\b|\banimate-spin\b/, `${path}: square, without spinners`);
    assert.doesNotMatch(text, /["'[]#[\da-f]{3,8}\b|\b(?:rgba?|hsla?|oklch)\(/i, `${path}: tokens`);
    assert.doesNotMatch(text, /<[a-z][^>]*\stitle=/, `${path}: data-hint, not title`);
  }
});
