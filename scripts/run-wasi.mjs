#!/usr/bin/env -S node --no-warnings
// Runs a WebAssembly test binary under Node. Cargo calls it; see .cargo/config.toml.
// The tests get the whole file system, so this MUST NOT run code that is not trusted.

import { readFile } from "node:fs/promises";
import { WASI } from "node:wasi";

const args = process.argv.slice(2);
const wasi = new WASI({
  version: "preview1",
  args,
  env: process.env,
  preopens: { "/": "/" },
});
const module = await WebAssembly.compile(await readFile(args[0]));
const instance = await WebAssembly.instantiate(module, wasi.getImportObject());
process.exitCode = wasi.start(instance);
