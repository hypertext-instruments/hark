// Colors and indentation for HARK.

import {
  HighlightStyle,
  StreamLanguage,
  type StringStream,
  indentService,
  syntaxHighlighting,
} from "@codemirror/language";
import type { EditorState, Extension } from "@codemirror/state";
import { tags } from "@lezer/highlight";

const list = (words: string) => new Set(words.split(" "));

const KEYWORDS = list(
  "rule private global include import const external meta scope patterns select condition " +
    "nocase fullword wide ascii xor base64 base64url urlenc hexenc redact and or not defined in " +
    "at matches contains icontains startswith istartswith endswith iendswith iequals within for " +
    "any all none of them where with",
);
const TYPES = list("string number bool list entry page log");
const LITERALS = list("true false undefined");

/** Whether the highlighting treats `word` as more than a name. A test compares it to the lexer. */
export const isKnownWord = (word: string): boolean =>
  KEYWORDS.has(word) || TYPES.has(word) || LITERALS.has(word);

interface State {
  inside: "" | "comment" | "bytes";
  /** The last token that was not a space or a comment. */
  before: string;
}

function token(stream: StringStream, state: State): string | null {
  if (state.inside) {
    const comment = state.inside === "comment";
    if (stream.skipTo(comment ? "*/" : "}")) {
      stream.match(comment ? "*/" : "}");
      state.inside = "";
    } else {
      stream.skipToEnd();
    }
    return comment ? "comment" : "number";
  }
  if (stream.eatSpace()) return null;
  if (stream.match("//")) {
    stream.skipToEnd();
    return "comment";
  }
  if (stream.match("/*")) {
    state.inside = "comment";
    return "comment";
  }

  const { before } = state;
  const next = (text: string, style: string | null) => {
    state.before = text;
    return style;
  };
  // A slash always begins a regular expression, because division is `\`.
  if (stream.match(/^\/(?:[^\\/]|\\.)*(?:\/[ism]*)?/)) return next("/", "regexp");
  if (stream.match(/^"(?:[^\\"]|\\.)*"?/)) return next('"', "string");
  // Only a byte pattern has a brace after `=`.
  if (before === "=" && stream.eat("{")) {
    state.inside = "bytes";
    return next("}", "number");
  }
  if (stream.match(/^!(?==)/)) return next("!", null);
  if (stream.match(/^[$#@!](?:[A-Za-z_]\w*\*?|\*)?/)) return next("$", "variableName.special");
  if (stream.match(/^(?:0x[\da-fA-F]+|\d+(?:\.\d+)?(?:ms|KB|MB|[smhd])?)\b/)) {
    return next("0", "number");
  }
  const name = stream.match(/^[A-Za-z_]\w*/);
  if (name && typeof name === "object") {
    const [word] = name;
    // After a dot, a word is a name, even if it is reserved elsewhere.
    if (before === ".") return next(word, "propertyName");
    if (before === "rule") return next(word, "variableName.definition");
    if (LITERALS.has(word)) return next(word, "bool");
    if (KEYWORDS.has(word)) return next(word, "keyword");
    if (TYPES.has(word)) return next(word, "typeName");
    if (stream.match(/^\s*\(/, false)) return next(word, "variableName.function");
    return next(word, "variableName");
  }
  if (stream.match("..")) return next("..", null);
  return next(stream.next() ?? "", null);
}

const language = StreamLanguage.define<State>({
  name: "hark",
  startState: () => ({ inside: "", before: "" }),
  token,
  languageData: {
    commentTokens: { line: "//", block: { open: "/*", close: "*/" } },
    closeBrackets: { brackets: ["(", "[", "{", '"'] },
    indentOnInput: /^\s*(?:[}\])]|(?:scope|patterns|select|condition)\s*:)$/,
  },
});

const SECTION = /^\s*(?:meta|scope|patterns|select|condition)\s*:/;

/** The column for a line that starts at `position`: two more in a rule, and in a section. */
function indentation(state: EditorState, position: number): number {
  const line = state.doc.lineAt(position);
  const own = line.text.slice(position - line.from).trimStart();
  let above = position === line.from ? line.number - 1 : line.number;
  const text = (number: number) => {
    const { from, text } = state.doc.line(number);
    return from === line.from ? text.slice(0, position - from) : text;
  };
  while (above > 0 && !text(above).trim()) above -= 1;
  if (above === 0) return 0;
  const width = (line: string) => line.length - line.trimStart().length;
  const last = text(above)
    .replace(/\s*\/\/.*$/, "")
    .trimEnd();

  if (SECTION.test(own) || own.startsWith("}")) {
    for (let number = above; number > 0; number -= 1) {
      const line = text(number);
      if (/^\s*(?:\w+\s+)*rule\b/.test(line)) return width(line) + (own.startsWith("}") ? 0 : 2);
    }
  }
  const opens = /[([{]$/.test(last) || /^\s*(?:meta|patterns|select|condition)\s*:$/.test(last);
  return Math.max(0, width(text(above)) + (opens ? 2 : 0) - (/^[)\]}]/.test(own) ? 2 : 0));
}

const colors = HighlightStyle.define([
  { tag: tags.keyword, color: "var(--color-code-keyword)" },
  { tag: tags.typeName, color: "var(--color-code-keyword)" },
  { tag: [tags.string, tags.regexp], color: "var(--color-code-string)" },
  { tag: [tags.number, tags.bool], color: "var(--color-code-number)" },
  { tag: tags.special(tags.variableName), color: "var(--color-code-pattern)" },
  { tag: tags.function(tags.variableName), color: "var(--color-code-function)" },
  { tag: tags.definition(tags.variableName), color: "var(--color-ink)", fontWeight: "600" },
  { tag: tags.comment, color: "var(--color-ink-3)" },
]);

export const hark: Extension = [
  language,
  indentService.of(({ state }, position) => indentation(state, position)),
  syntaxHighlighting(colors),
];
