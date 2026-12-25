// The built package, for the tests. They run in Node, which has no bundler to find it.

import { readFileSync } from "node:fs";
import type * as Hark from "@hypertext-instruments/hark";

const pkg = new URL("../../crates/hark-wasm/pkg/", import.meta.url);
const hark = (await import(new URL("hark.js", pkg).href)) as typeof Hark;
hark.initSync({ module: readFileSync(new URL("hark_bg.wasm", pkg)) });

export type Compiled = Hark.Rules;
export const { compile, format } = hark;
