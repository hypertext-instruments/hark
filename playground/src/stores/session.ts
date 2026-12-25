// What is on the page: the rules, the recording, and the last scan.

import type { Diagnostic, PatternMatch } from "@hypertext-instruments/hark";
import { createSignal } from "solid-js";
import { Editor } from "../lib/editor.ts";
import { Stopped, startEngine } from "../lib/engine.ts";
import {
  EXAMPLES,
  type Example,
  RECORDINGS,
  type RecordingId,
  isRecordingId,
} from "../lib/examples.ts";
import { reason } from "../lib/format.ts";
import type { Summary } from "../lib/har.ts";
import type { ScanResult } from "../lib/protocol.ts";
import { type Shared, decodeLink, encodeLink } from "../lib/share.ts";
import { loadExample, loadRules, saveExample, saveRules } from "../lib/storage.ts";
import { notify } from "./status.ts";

/** A scan that took longer than this runs only when asked. In milliseconds. */
const QUICK = 700;
/** A scan that takes longer than this says so, and can be stopped. */
const NOTICEABLE = 300;

export type View = "matches" | "request" | "json";

/** How the result relates to the rules. All but `done` mean that it is out of date, or missing. */
export type Phase = "waiting" | "scanning" | "done" | "errors" | "changed" | "stopped" | "failed";

export interface Recording {
  name: string;
  file: Blob;
  requests: Summary[];
  /** Set if it is one of the examples. */
  example?: RecordingId | undefined;
}

const { loaded, tools, scanner } = startEngine();

const [engine, setEngine] = createSignal<"loading" | "ready" | "failed">("loading");
const [failure, setFailure] = createSignal<string>();
const [recording, setRecording] = createSignal<Recording>();
const [result, setResult] = createSignal<ScanResult>();
const [phase, setPhase] = createSignal<Phase>("waiting");
const [problems, setProblems] = createSignal<Diagnostic[]>([]);
const [view, setView] = createSignal<View>("matches");
const [selected, setSelected] = createSignal<number>();
const [focus, setFocus] = createSignal<PatternMatch>();
const [replaced, setReplaced] = createSignal<string>();

export {
  engine,
  /** Why HARK did not start, or why the last scan failed. */
  failure,
  /** The match to scroll to. */
  focus,
  phase,
  problems,
  recording,
  /** The user's own rules, while those of a link are in their place. */
  replaced,
  result,
  /** The index of the request that is open. */
  selected,
  setReplaced,
  setView,
  tools,
  view,
};

/** Counts the edits, so that an answer about older rules is dropped. */
let edition = 0;
/** Counts the scans, so that only the last one changes the page. */
let turn = 0;
/** Whether a scan runs, even if the page does not say so yet. */
let busy = false;
/** Whether the scanner has yet to get the recording. */
let unsent = true;
let quick = true;
let timer: ReturnType<typeof setTimeout> | undefined;

export const editor = new Editor({
  onChange: changed,
  onRun: () => void run(),
  onFormat: () => void formatRules(),
});

export function fail(error: unknown): void {
  if (!(error instanceof Stopped)) notify(reason(error), "error");
}

// Rules

function changed(): void {
  edition += 1;
  saveRules(editor.rules);
  const example = recording()?.example;
  if (example) saveExample(example);
  if (location.hash) history.replaceState(null, "", location.pathname + location.search);
  schedule();
}

function schedule(): void {
  clearTimeout(timer);
  timer = setTimeout(() => update().catch(fail), 250);
}

/** Checks the rules. Returns whether they can run, or nothing if they changed meanwhile. */
async function check(): Promise<boolean | undefined> {
  const current = edition;
  const found = await tools.call("check", { rules: editor.rules });
  if (current !== edition) return undefined;
  setProblems(found);
  editor.mark(found);
  const valid = !found.some(({ severity }) => severity === "error");
  if (!valid) setPhase("errors");
  return valid;
}

/** Checks the rules, and scans if that is quick. */
async function update(): Promise<void> {
  if (!(await check())) return;
  if (quick) await scan();
  else setPhase("changed");
}

export async function formatRules(): Promise<void> {
  const current = edition;
  try {
    const rules = await tools.call("format", { rules: editor.rules });
    if (current === edition) editor.replace(rules);
  } catch {
    notify("The rules have an error, so they cannot be formatted", "warn");
    const problem = problems().find(({ severity }) => severity === "error");
    if (problem) editor.go(problem);
  }
}

// Scans

async function scan(): Promise<void> {
  const file = recording();
  if (!file) return;
  if (busy) endScan();
  const current = edition;
  const mine = (turn += 1);
  const slow = setTimeout(() => setPhase("scanning"), NOTICEABLE);
  const ask = { rules: editor.rules, ...(unsent && { recording: file.file }) };
  busy = true;
  unsent = false;
  try {
    const found = await scanner.call("scan", ask);
    if (mine !== turn) return;
    quick = found.time < QUICK;
    if (current !== edition) {
      setPhase("changed");
      return;
    }
    setResult(found);
    setPhase("done");
  } catch (error) {
    if (mine !== turn) return;
    // The next scan starts afresh, whatever went wrong in this one.
    endScan();
    setFailure(reason(error));
    setPhase("failed");
  } finally {
    clearTimeout(slow);
    if (mine === turn) busy = false;
  }
}

/** Ends the scan that runs, if any. The next one needs the recording again. */
function endScan(): void {
  scanner.stop();
  turn += 1;
  busy = false;
  unsent = true;
}

export function stop(): void {
  endScan();
  quick = false;
  setPhase("stopped");
}

/** Runs the rules now, however long that takes. */
export async function run(): Promise<void> {
  clearTimeout(timer);
  try {
    if (await check()) await scan();
  } catch (error) {
    fail(error);
  }
}

// Recordings

async function openRecording(next: Omit<Recording, "requests">): Promise<void> {
  const requests = await tools.call("open", { recording: next.file });
  if (busy) endScan();
  unsent = true;
  quick = true;
  setResult(undefined);
  setPhase("waiting");
  setView("matches");
  setSelected(undefined);
  setFocus(undefined);
  setRecording({ ...next, requests });
}

async function openExampleRecording(id: RecordingId): Promise<void> {
  if (recording()?.example === id) return;
  const { name, url } = RECORDINGS[id];
  const response = await fetch(url);
  if (!response.ok) throw new Error(`${name} did not load.`);
  await openRecording({ name, file: await response.blob(), example: id });
}

export async function openExample({ rules, recording }: Example): Promise<void> {
  try {
    await openExampleRecording(recording);
    editor.replace(rules);
    schedule();
  } catch (error) {
    fail(error);
  }
}

/** Opens recordings and files of rules. */
export async function openFiles(files: Iterable<File>): Promise<void> {
  try {
    for (const file of files) {
      if (file.name.endsWith(".hark")) editor.replace(await file.text());
      else await openRecording({ name: file.name, file });
    }
    schedule();
  } catch (error) {
    fail(error);
  }
}

/** Shows a request, and one match in it if there is one to show. */
export function openRequest(index: number, match?: PatternMatch): void {
  setSelected(index);
  setFocus(match);
  setView("request");
}

// Links

export async function share(): Promise<void> {
  try {
    const example = recording()?.example;
    const hash = await encodeLink({ rules: editor.rules, ...(example && { recording: example }) });
    history.replaceState(null, "", hash);
    const what = example ? "" : ". Your recording is not part of it";
    try {
      await navigator.clipboard.writeText(location.href);
      notify(`Copied a link to these rules${what}`, "ok");
    } catch {
      notify(`The address of this page is now a link to these rules${what}`, "ok");
    }
  } catch (error) {
    fail(error);
  }
}

async function readLink(): Promise<Shared | undefined> {
  try {
    return await decodeLink(location.hash);
  } catch {
    notify("This link is damaged, so its rules could not be read", "error");
    return undefined;
  }
}

/** Opens what the link holds, or the rules from last time, or the first example. */
export async function startSession(): Promise<void> {
  loaded.then(
    () => setEngine("ready"),
    (error: unknown) => {
      setFailure(reason(error));
      setEngine("failed");
    },
  );
  const example = EXAMPLES[0]!;
  const saved = loadRules();
  const { hash } = location;
  const shared = await readLink();
  const rules = shared?.rules ?? saved ?? example.rules;
  editor.replace(rules);
  if (shared) {
    // Opening a link does not replace the saved rules. Editing what it brought does.
    history.replaceState(null, "", hash);
    if (saved !== undefined) saveRules(saved);
    if (saved !== undefined && saved !== rules) setReplaced(saved);
  }
  const id = shared ? shared.recording : loadExample();
  try {
    await openExampleRecording(isRecordingId(id) ? id : example.recording);
    schedule();
  } catch (error) {
    fail(error);
  }
}
