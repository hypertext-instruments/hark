// Highlights HARK in the code blocks of the book. mdBook runs this after its own highlighting,
// which skips languages that it does not know.
"use strict";

hljs.registerLanguage("hark", () => {
  const word = "[A-Za-z_][A-Za-z0-9_]*";
  const escape = { className: "subst", begin: /\\(x[0-9a-fA-F]{2}|u\{[0-9a-fA-F]+\}|.)/ };
  const comments = [hljs.C_LINE_COMMENT_MODE, hljs.C_BLOCK_COMMENT_MODE];
  const string = { className: "string", begin: '"', end: '"', illegal: "\\n", contains: [escape] };
  return {
    keywords: {
      $pattern: word,
      keyword:
        "rule private global include import const external meta scope patterns select condition " +
        "nocase fullword wide ascii xor base64 base64url urlenc hexenc redact and or not defined " +
        "in at matches contains icontains startswith istartswith endswith iendswith iequals " +
        "within for any all none of them where with",
      literal: "true false undefined",
    },
    contains: [
      ...comments,
      string,
      // A slash always begins a regular expression, because division is `\`.
      {
        className: "regexp",
        begin: /\/(?![/*])/,
        end: /\/[ism]*/,
        illegal: "\\n",
        contains: [{ begin: /\\./ }],
      },
      // Only a byte pattern has a brace after `=`.
      { begin: /=\s*(?=\{)/, contains: [{ className: "number", begin: /\{/, end: /\}/ }] },
      { className: "variable", begin: "[$#@!]" + word + "\\*?" },
      { className: "variable", begin: /\$\*?/ },
      { beginKeywords: "rule", end: /(?=[:{])/, contains: [{ className: "title", begin: word }] },
      // After a dot, a word is a name, even if it is reserved elsewhere.
      { begin: "\\.\\s*" + word },
      {
        className: "number",
        begin: /\b(0x[0-9a-fA-F]+|\d+(\.\d+)?(ms|KB|MB|[smhd])?)\b/,
      },
    ],
  };
});

for (const block of document.querySelectorAll("code.language-hark")) {
  hljs.highlightBlock(block);
}
