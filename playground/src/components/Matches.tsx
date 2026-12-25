// The matches of the last scan: one block for each, with the places that prove it.

import type { Match, PatternMatch } from "@hypertext-instruments/hark";
import { For, type JSX, Show } from "solid-js";
import { count } from "../lib/format.ts";
import type { ScanResult } from "../lib/protocol.ts";
import { openRequest } from "../stores/session.ts";
import Paged from "./Paged.tsx";
import { Empty } from "./States.tsx";

const MATCHES = 100;
const PLACES = 5;
/** The most requests of a match, and of notes, to show. */
const LINKS = 20;

const leftOut = (left: number) => `${count(left)} more places matched, which are not shown.`;

/** A strip that says what is missing or went wrong. */
export function Note(props: { error?: boolean; children: JSX.Element }) {
  return (
    <p
      class="flex items-baseline gap-2.5 border-b px-3 py-2 text-ink"
      classList={{
        "border-err/30 bg-err/5": props.error,
        "border-warn/30 bg-warn/5": !props.error,
      }}
    >
      <span
        class="size-1.5 shrink-0 -translate-y-px"
        classList={{ "bg-err": props.error, "bg-warn": !props.error }}
      />
      <span class="wrap-anywhere">{props.children}</span>
    </p>
  );
}

function Evidence(props: { found: PatternMatch; withRequest: boolean }) {
  return (
    <button
      type="button"
      data-hint="Show it in the request"
      class="flex w-full items-baseline gap-3 px-3 py-1 text-left font-mono text-[12px] leading-5 hover:bg-hover max-[600px]:flex-wrap max-[600px]:gap-y-0"
      onClick={() => openRequest(props.found.entry, props.found)}
    >
      <span class="shrink-0 text-code-pattern">{props.found.pattern}</span>
      <span class="max-w-[45%] shrink-0 truncate text-ink-3">
        {props.withRequest ? `${props.found.entry}: ` : ""}
        {props.found.target}
      </span>
      <span class="min-w-0 flex-1 truncate text-ink max-[600px]:basis-full">
        <Show when={props.found.textEncoding}>
          <span class="text-ink-3">Base64 </span>
        </Show>
        {props.found.text.slice(0, 300)}
      </span>
    </button>
  );
}

function MatchBlock(props: { match: Match }) {
  const where = () => {
    const { scope, page } = props.match;
    return { entry: "", page: `Page ${page ?? ""}`, log: "Whole recording" }[scope];
  };
  return (
    <article class="border-b border-line bg-panel">
      <header class="flex flex-wrap items-center gap-x-2 gap-y-1.5 px-3 pt-2.5 pb-2">
        <span class="size-1.5 shrink-0 bg-warn" />
        <h3 class="font-mono text-ui font-medium text-ink select-text wrap-anywhere">
          {props.match.rule}
        </h3>
        <For each={props.match.tags}>{(tag) => <span class="tag">{tag}</span>}</For>
        <span class="ml-auto flex flex-wrap items-center gap-x-2.5 gap-y-1 text-label text-ink-3">
          {where()}
          <For each={props.match.entries.slice(0, LINKS)}>
            {(entry) => (
              <button
                type="button"
                class="text-ink-2 underline decoration-ink-4 underline-offset-2 hover:text-ink"
                onClick={() => openRequest(entry)}
              >
                Request {entry}
              </button>
            )}
          </For>
          <Show when={props.match.entries.length > LINKS}>
            and {count(props.match.entries.length - LINKS)} more
          </Show>
        </span>
      </header>
      <Show when={Object.keys(props.match.meta).length > 0}>
        <dl class="pairs gap-y-1 px-3 pb-2.5 text-label select-text">
          <For each={Object.entries(props.match.meta)}>
            {([name, value]) => (
              <>
                <dt class="text-ink-3 wrap-anywhere">{name}</dt>
                <dd class="text-ink-2 wrap-anywhere">{String(value)}</dd>
              </>
            )}
          </For>
        </dl>
      </Show>
      <Show when={props.match.matches.length > 0}>
        <div class="border-t border-line-soft bg-well py-1">
          <Paged items={props.match.matches} size={PLACES} noun="places">
            {(found) => <Evidence found={found()} withRequest={props.match.scope !== "entry"} />}
          </Paged>
        </div>
      </Show>
    </article>
  );
}

export default function Matches(props: { result: ScanResult }) {
  const report = () => props.result.report;
  return (
    <>
      <Show when={props.result.left}>{(left) => <Note>{leftOut(left())}</Note>}</Show>
      <For each={report().errors.slice(0, LINKS)}>
        {({ message }) => <Note error>{message}</Note>}
      </For>
      <For each={report().warnings.slice(0, LINKS)}>
        {({ entry, message }) => (
          <Note>
            Request {entry}: {message}
          </Note>
        )}
      </For>
      <Show
        when={report().matches.length > 0}
        fallback={
          <Empty
            icon="search"
            title={report().errors.length ? "Some rules did not finish" : "Nothing matches"}
          >
            {report().errors.length
              ? "They reached a limit, so it is not known whether they match."
              : "No request in this recording matches the rules."}
          </Empty>
        }
      >
        <Paged items={report().matches} size={MATCHES} noun="matches">
          {(match) => <MatchBlock match={match()} />}
        </Paged>
      </Show>
    </>
  );
}
