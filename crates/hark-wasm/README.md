# @hypertext-instruments/hark

Matches [HARK](https://github.com/hypertext-instruments/hark) rules against HTTP
Archive (HAR) files, in a browser or Node. Files are scanned where the code runs, and are
not sent anywhere.

```sh
npm install @hypertext-instruments/hark
```

```js
import init, { compile } from "@hypertext-instruments/hark";

await init();

const rules = compile(`
  rule server_error {
    condition:
      response.status in (500..599)
  }
`);
// `file` is a File, such as one from an <input type="file">.
const { matches, errors } = rules.scan(await file.text());
for (const match of matches) {
  console.log(match.rule, match.entries);
}
```

- `compile(rules, options?)` throws an error with a `diagnostics` array if the rules have
  errors. The `include` option supplies the files that rules include.
- `rules.scan(har, options?)` takes the text or bytes of a HAR file. Its options set external
  values and limits, and `redactAll`.
- `errors` in a report lists the rules that reached a limit, so that whether they match is
  unknown. Do not read an empty `matches` as "nothing found" without looking at it.
- `format(rules)` formats a rule file.
- `rules.free()` releases the memory of rules that are no longer needed.

The types in the package describe every option and result. The book has
[more examples](https://hypertext-instruments.github.io/hark/embedding/javascript.html).

A scan blocks until it is done. In a page, run large files in a Web Worker.

In Node, load the module from its file rather than with `init()`:

```js
import { readFileSync } from "node:fs";
import { compile, initSync } from "@hypertext-instruments/hark";

const wasm = import.meta.resolve("@hypertext-instruments/hark/hark_bg.wasm");
initSync({ module: readFileSync(new URL(wasm)) });
```

HAR files often hold live credentials, and so can the `text` of a match. Patterns marked
`redact`, or all of them with `redactAll`, are reported as hashes.
