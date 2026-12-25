import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { IndentContext, ensureSyntaxTree, getIndentation } from "@codemirror/language";
import { EditorState } from "@codemirror/state";
import { classHighlighter, highlightTree } from "@lezer/highlight";
import { position } from "../src/lib/editor.ts";
import { hark, isKnownWord } from "../src/lib/language.ts";
import { format } from "./hark.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url)).toString();

function colors(text: string): [string, string][] {
  const state = EditorState.create({ doc: text, extensions: hark });
  const found: [string, string][] = [];
  const tree = ensureSyntaxTree(state, text.length, 5000)!;
  highlightTree(tree, classHighlighter, (from, to, style) => {
    found.push([text.slice(from, to), style.replaceAll("tok-", "")]);
  });
  return found;
}

test("every reserved word has a color", () => {
  const lexer = read("crates/hark-syntax/src/lexer.rs");
  const words = /RESERVED: &\[&str\] = &\[(.*?)\]/s.exec(lexer)![1]!.match(/\w+/g)!;
  assert.ok(words.length > 50);
  assert.deepEqual(
    words.filter((word) => !isKnownWord(word)),
    [],
  );
});

test("what looks alike is told apart", () => {
  const found = colors(
    "rule r { patterns: $a = { 4D ?? } $b = /a\\/b/i in entry.log\n" +
      "condition: #a != 2KB and x.matches \\ 0x1F .. 3 /* a\nb */ and count(//x\n$) }",
  );
  const of = (text: string) => found.find(([part]) => part === text)?.[1];
  assert.equal(of("{ 4D ?? }"), "number");
  assert.equal(of("/a\\/b/i"), "string2");
  assert.equal(of("//x"), "comment");
  assert.equal(of("#a"), "variableName2");
  assert.equal(of("2KB"), "number");
  assert.equal(of("matches"), "propertyName");
  assert.equal(of("log"), "propertyName");
  assert.equal(of("entry"), "typeName");
  assert.equal(of("b */"), "comment");
  assert.equal(of("$"), "variableName2");
});

test("a new line gets the indentation of formatted rules", () => {
  const rules = format(read("rules/examples.hark"));
  const state = EditorState.create({ doc: rules, extensions: hark });
  let wrong = 0;
  let sections = 0;
  for (let number = 2; number <= state.doc.lines; number += 1) {
    const { from, text } = state.doc.line(number);
    const width = text.length - text.trimStart().length;
    const got = getIndentation(new IndentContext(state), from);
    if (/^\s*(?:\w+:|\})/.test(text)) {
      sections += 1;
      assert.equal(got, width, `line ${number}: ${text}`);
    } else if (text.trim() && got !== width) {
      wrong += 1;
    }
  }
  assert.ok(sections > 40);
  // Conditions that continue on a line of their own are a matter of taste.
  assert.ok(wrong < state.doc.lines / 5, `${wrong} of ${state.doc.lines}`);
});

test("columns count characters", () => {
  const { doc } = EditorState.create({ doc: 'a\n"😀é" x' });
  assert.equal(doc.sliceString(position(doc, 2, 6), position(doc, 2, 7)), "x");
  assert.equal(position(doc, 9, 99), doc.length);
});
