# From JavaScript

The package `hark-wasm` runs HARK in a browser and in Node, as WebAssembly. Everything happens where
the code runs, so a page can scan a recording without uploading it.

## Getting the package

It is not on npm yet, so build it. This needs [Rust](https://rustup.rs), Node and
[wasm-pack](https://wasm-bindgen.github.io/wasm-pack/):

```sh
git clone https://github.com/hypertext-instruments/hark
cd hark
wasm-pack build crates/hark-wasm --target web --profile wasm-release-lto
npm pack ./crates/hark-wasm/pkg
```

The last command makes one file, with the version in its name. Install it in your own project, where
`../hark` is the folder from above:

```sh
npm install ../hark/hark-wasm-*.tgz
```

On Windows, write the whole name of the file instead of the `*`.

It has types for TypeScript. The browser downloads about 1 MB, if your server compresses files.

## In a browser

`init` loads the WebAssembly file, and has to finish before anything else is called:

```js
import init, { compile } from "hark-wasm";

await init();

const rules = compile("rule server_error { condition: response.status >= 500 }");

document.querySelector("input[type=file]").onchange = async (event) => {
  const [file] = event.target.files;
  const { matches, errors } = rules.scan(await file.text());
  console.log(matches, errors);
};
```

This works as it is with [Vite](https://vite.dev). Without a bundler, copy the folder
`crates/hark-wasm/pkg` to your site, and import `./pkg/hark_wasm.js` from a
`<script type="module">`. The page has to come from a web server, because browsers do not load
modules from a file on the disk.

## In Node

Node loads the WebAssembly file from the disk:

```js,node
import { readFileSync } from "node:fs";
import { compile, initSync } from "hark-wasm";

const wasm = new URL(import.meta.resolve("hark-wasm/hark_wasm_bg.wasm"));
initSync({ module: readFileSync(wasm) });

const rules = compile("rule server_error { condition: response.status >= 500 }");
const { matches, errors } = rules.scan(readFileSync("capture.har"));
for (const match of matches) {
  console.log(match.rule, match.entries);
}
for (const error of errors) {
  console.error(error.message);
}
```

For [shop.har](../examples/shop.har), it prints:

```text
server_error [ 5 ]
```

The other examples on this page use the same recording, as `har`.

## Reading the report

`scan` takes the text or the bytes of a recording, and gives an object with three lists:

| List | Contents |
| --- | --- |
| `matches` | The matches, with the fields of [the output of the command](../cli/output.md) |
| `errors` | The rules that [reached a limit](../problems/scans.md#a-rule-reached-a-limit) |
| `warnings` | Parts of the recording that could not be read |

> **Always look at `errors`.** Whether these rules match is not known, so an empty `matches` alone
> does not mean that nothing was found.

`scan` throws an error if the recording is not a HAR file.

## Mistakes in the rules

`compile` throws an error if the rules have one. Its `message` looks as it does on the command
line, and its `diagnostics` say where each problem is:

```js,run
try {
  compile("rule slow {\n  condition: tim > 2s\n}");
} catch (error) {
  if (error.name !== "RuleErrors") throw error;
  for (const problem of error.diagnostics) {
    console.log(`${problem.line}:${problem.column}: ${problem.message}`);
  }
}
```

```text
2:14: unknown name `tim`
```

Warnings do not stop anything. They are in `rules.warnings`, in the same form.

## Settings and limits

The options of `scan` are those of the command: the [settings](../rules/files.md#settings) that
rules declare as `external`, the limits, and whether to hide all matched text:

```js,run
const rules = compile(String.raw`
  external number SLOW = 1s

  rule slow {
    patterns:
      $path = /\/v1\/\w+/ in request.url
    condition:
      $path and time > SLOW
  }
`);
const { matches } = rules.scan(har, {
  externals: { SLOW: 2000 },
  limits: { steps: 100_000_000 },
  redactAll: true,
});
console.log(matches[0].matches[0].text);
```

```text
sha256:7c8314de4242dc77
```

`String.raw` keeps JavaScript from changing the `\` in regular expressions. Rules in a file of their
own do not need that.

`rules.externals` lists the settings that the rules declare.

## Rules that include others

There is no disk to read from, so `include` calls a function of yours with the path. It gives the
text, or nothing if there is no such file:

```js,run
const files = {
  "common.hark": "private rule failed { condition: response.status >= 400 }",
};
const main = `
  include "common.hark"
  rule slow_failure { condition: failed and time > 2s }
`;
const rules = compile(main, { include: (path) => files[path] });
console.log(rules.names);
```

```text
[ 'failed', 'slow_failure' ]
```

The function cannot be asynchronous. If the rules come from a server, download all of them first.

## Keeping a page responsive

A scan blocks the page until it is done, which you notice with a large recording. Run it in a
[worker](https://developer.mozilla.org/docs/Web/API/Web_Workers_API) instead. This is `worker.js`:

```js
import init, { compile } from "hark-wasm";

const ready = init();

onmessage = async ({ data: { rules, file } }) => {
  await ready;
  const compiled = compile(rules);
  try {
    postMessage(compiled.scan(await file.arrayBuffer()));
  } finally {
    compiled.free();
  }
};
```

And this is the page:

```js
const worker = new Worker(new URL("./worker.js", import.meta.url), { type: "module" });

worker.onmessage = ({ data: { matches, errors } }) => {
  console.log(matches, errors);
};
worker.postMessage({ rules, file });
```

`rules` is the text of the rules, and `file` comes from a file input. JavaScript does not see how
much memory compiled rules need, so call `free()` on those that you no longer use.

## Formatting

`format` does what [`hark fmt`](../cli/check.md#hark-fmt) does, for a page where people write rules:

```js,run
console.log(format("rule a{condition:response.status==404}"));
```

```text
rule a { condition: response.status == 404 }
```

Functions of your own, which [the Rust library](rust.md#your-own-functions) can add, are not
possible from JavaScript yet.
