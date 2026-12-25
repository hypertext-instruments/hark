// Runs HARK away from the page, so that the page stays responsive.

import {
  type Report,
  type RuleErrors,
  type Rules,
  compile,
  format,
  initSync,
} from "@hypertext-instruments/hark";
import { otherPlace, parseEntries, sections, summarize } from "./har.ts";
import { trim } from "./report.ts";
import type { Call, Kind, Reply, Requests } from "./protocol.ts";

type Handlers = {
  [K in Kind]: (ask: Requests[K]["ask"]) => Requests[K]["answer"] | Promise<Requests[K]["answer"]>;
};

let entries: ReturnType<typeof parseEntries> = [];
let scanned = new Uint8Array();

// There are no other files here, which the message about an `include` then says.
const options = { include: () => null };

function withRules<T>(text: string, use: (rules: Rules) => T): T {
  const rules = compile(text, options);
  try {
    return use(rules);
  } finally {
    try {
      rules.free();
    } catch {
      // After a crash this fails as well. The error to report is that of the crash.
    }
  }
}

function scanOrExplain(rules: Rules): Report {
  try {
    return rules.scan(scanned);
  } catch (error) {
    if (error instanceof WebAssembly.RuntimeError) {
      throw new Error(
        "HARK stopped, most likely because it ran out of memory. More precise patterns or a " +
          "smaller recording can help.",
      );
    }
    // The package passes the report on as one string of JSON. Millions of matches do not fit in
    // one, and every browser says so in its own way.
    const tooLong =
      error instanceof SyntaxError ||
      error instanceof RangeError ||
      /string longer/.test(String(error));
    if (!tooLong) throw error;
    throw new Error("There are too many matches for a browser. Make the patterns more precise.");
  }
}

const isRuleErrors = (error: unknown): error is RuleErrors =>
  error instanceof Error && error.name === "RuleErrors";

const handlers: Handlers = {
  check({ rules }) {
    try {
      return withRules(rules, ({ warnings }) => warnings);
    } catch (error) {
      if (isRuleErrors(error)) return error.diagnostics;
      throw error;
    }
  },
  format: ({ rules }) => format(rules),
  async open({ recording }) {
    entries = parseEntries(await recording.arrayBuffer());
    return entries.map(summarize);
  },
  entry({ index, targets }) {
    const entry = entries[index] ?? {};
    const usual = sections(entry);
    const others = targets.flatMap((target) => otherPlace(entry, target) ?? []);
    return { sections: usual, others };
  },
  async scan({ rules, recording }) {
    if (recording) scanned = new Uint8Array(await recording.arrayBuffer());
    return withRules(rules, (compiled) => {
      const start = performance.now();
      const report = scanOrExplain(compiled);
      const time = performance.now() - start;
      return { ...trim(report), time };
    });
  },
};

let queue: Promise<unknown> = Promise.resolve();

async function run({ id, kind, ask }: Call): Promise<void> {
  let reply: Reply;
  try {
    const handler = handlers[kind] as (ask: unknown) => unknown;
    reply = { id, answer: await handler(ask) };
  } catch (error) {
    reply = { id, error: error instanceof Error ? error.message : String(error) };
  }
  postMessage(reply);
}

// The page sends the compiled module first. One call finishes before the next one starts.
onmessage = ({ data }: MessageEvent<WebAssembly.Module | Call>) => {
  if (data instanceof WebAssembly.Module) initSync({ module: data });
  else queue = queue.then(() => run(data));
};
