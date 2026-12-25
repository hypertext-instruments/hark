// What the last scan found: its matches, the request that is open, or the report as JSON.

import {
  For,
  type JSX,
  Match,
  Show,
  Switch,
  createEffect,
  createMemo,
  createSignal,
  onCleanup,
} from "solid-js";
import { count } from "../lib/format.ts";
import { prettyJson } from "../lib/json.ts";
import type { ScanResult } from "../lib/protocol.ts";
import { trim } from "../lib/report.ts";
import {
  type Phase,
  type View,
  engine,
  failure,
  focus,
  phase,
  result,
  selected,
  setView,
  stop,
  view,
} from "../stores/session.ts";
import { RUN_KEY } from "../lib/keys.ts";
import { Button, Segmented } from "./Controls.tsx";
import Header from "./Header.tsx";
import Matches, { Note } from "./Matches.tsx";
import Request from "./Request.tsx";
import { Empty, ErrorPanel } from "./States.tsx";

const VIEWS: readonly View[] = ["matches", "request", "json"];
/** The most matches, errors and warnings to write as JSON, and the most places in all. */
const JSON_ITEMS = 500;
const JSON_PLACES = 1000;

/** Why the results are not those of the rules on screen. */
const STALE: Partial<Record<Phase, { text: string; hint: string }>> = {
  scanning: { text: "Scanning", hint: "The scan is running · Esc to stop" },
  errors: { text: "Out of date", hint: "Fix the errors in the rules to scan again" },
  changed: { text: "Out of date", hint: `The rules changed since this scan · ${RUN_KEY} to run` },
  stopped: { text: "Stopped", hint: `The scan was stopped · ${RUN_KEY} to run again` },
};

function Scroll(props: { hidden?: boolean; children: (scroller: HTMLElement) => JSX.Element }) {
  let scroller!: HTMLDivElement;
  return (
    <div
      ref={scroller}
      hidden={props.hidden}
      tabIndex={0}
      class="min-h-0 flex-1 overflow-y-auto bg-well"
    >
      {props.children(scroller)}
    </div>
  );
}

function Scanning() {
  const started = performance.now();
  const [elapsed, setElapsed] = createSignal(0);
  const timer = setInterval(() => setElapsed(performance.now() - started), 100);
  onCleanup(() => clearInterval(timer));
  return (
    <div class="flex justify-center px-6 py-10" role="status">
      <div class="h-fit w-full max-w-[400px] border border-line bg-panel-2">
        <div class="flex h-8 items-center gap-2 border-b border-line px-3">
          <span class="size-1.5 animate-blink bg-live" />
          <span class="label text-ink-2">Scanning</span>
        </div>
        <div class="space-y-3 p-3">
          <div class="relative h-1.5 overflow-hidden border border-line-soft bg-well">
            <div class="absolute inset-y-0 left-0 w-1/4 animate-sweep bg-ink-3" />
          </div>
          <div class="flex items-center">
            <span class="num text-micro text-ink-3">{(elapsed() / 1000).toFixed(1)} s</span>
            <Button class="ml-auto" icon="stop" hint="Stop the scan · Esc" onClick={stop}>
              Stop
            </Button>
          </div>
        </div>
      </div>
    </div>
  );
}

const JSON_COLOR = {
  key: "text-code-pattern",
  string: "text-code-string",
  number: "text-code-number",
  plain: "text-ink-3",
} as const;

function Json(props: { result: ScanResult }) {
  /** The start of the report. All of it could be too much text for the page. */
  const start = createMemo(() => {
    const { matches, errors, warnings } = props.result.report;
    return trim(
      {
        matches: matches.slice(0, JSON_ITEMS),
        errors: errors.slice(0, JSON_ITEMS),
        warnings: warnings.slice(0, JSON_ITEMS),
      },
      JSON_PLACES,
    );
  });
  const cut = () => {
    const { matches, errors, warnings } = props.result.report;
    const longest = Math.max(matches.length, errors.length, warnings.length);
    return start().left + props.result.left > 0 || longest > JSON_ITEMS;
  };
  return (
    <>
      <Show when={cut()}>
        <Note>This is only the start of the report, which is too long to show.</Note>
      </Show>
      <pre class="evidence p-3 text-[12px] leading-5 whitespace-pre-wrap">
        <For each={prettyJson(start().report)}>
          {({ kind, text }) => <span class={JSON_COLOR[kind]}>{text}</span>}
        </For>
      </pre>
    </>
  );
}

/** What there is instead of results. */
function Missing() {
  return (
    <Switch>
      <Match when={phase() === "scanning"}>
        <Scanning />
      </Match>
      <Match when={phase() === "errors"}>
        <Empty icon="code" title="The rules have errors">
          They run on the recording once the errors are fixed.
        </Empty>
      </Match>
      <Match when={phase() === "stopped"}>
        <Empty icon="stop" title="Stopped">
          The scan was stopped before it finished.
        </Empty>
      </Match>
    </Switch>
  );
}

export default function ResultsPane() {
  let pane!: HTMLElement;
  const name = (which: View): string => {
    const found = result()?.report.matches.length;
    if (which === "matches") return found === undefined ? "Matches" : `Matches ${count(found)}`;
    if (which === "request") return selected() === undefined ? "Request" : `Request ${selected()}`;
    return "JSON";
  };
  const unavailable = (which: View) =>
    (which === "request" && selected() === undefined) || (which === "json" && !result());

  // On a small screen, the results can be out of sight.
  createEffect(() => {
    if (focus() || selected() !== undefined) pane.scrollIntoView({ block: "nearest" });
  });

  return (
    <section
      ref={pane}
      aria-label="Results"
      class="flex min-h-0 min-w-0 flex-1 flex-col max-[900px]:h-[85%] max-[900px]:flex-none"
    >
      <Header
        icon="search"
        title="Results"
        actions={
          <Segmented
            options={VIEWS}
            value={view()}
            onChange={setView}
            format={name}
            disabled={unavailable}
            label="What to show"
            hint="The matches, the request that is open, or the report as a program gets it"
          />
        }
      >
        <Show when={result() && STALE[phase()]}>
          {(stale) => (
            <span class="tag border-warn/40 text-warn" data-hint={stale().hint}>
              {stale().text}
            </span>
          )}
        </Show>
      </Header>
      <Switch>
        <Match when={engine() === "failed"}>
          <Scroll>
            {() => (
              <ErrorPanel
                title="HARK could not start"
                error={failure() ?? ""}
                retry={() => location.reload()}
              />
            )}
          </Scroll>
        </Match>
        <Match when={phase() === "failed" && view() !== "request"}>
          <Scroll>{() => <ErrorPanel title="The scan failed" error={failure() ?? ""} />}</Scroll>
        </Match>
        <Match when={true}>
          {/* Hidden and not removed, so that coming back from a request finds the same place. */}
          <Scroll hidden={view() !== "matches"}>
            {() => (
              <Show when={result()} fallback={<Missing />}>
                {(result) => <Matches result={result()} />}
              </Show>
            )}
          </Scroll>
          <Show when={view() === "request" && selected() !== undefined}>
            <Scroll>{(scroller) => <Request index={selected()!} scroller={scroller} />}</Scroll>
          </Show>
          <Show when={view() === "json" && result()}>
            {(result) => <Scroll>{() => <Json result={result()} />}</Scroll>}
          </Show>
        </Match>
      </Switch>
    </section>
  );
}
