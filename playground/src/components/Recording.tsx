// The requests of the recording. Only the rows in view are drawn, since a recording can have
// tens of thousands.

import {
  For,
  Show,
  createEffect,
  createMemo,
  createSignal,
  on,
  onCleanup,
  onMount,
} from "solid-js";
import { count, duration } from "../lib/format.ts";
import type { Summary } from "../lib/har.ts";
import { openRequest, recording, result, selected } from "../stores/session.ts";
import { Toggle } from "./Controls.tsx";
import Header from "./Header.tsx";

/** The height of a row in px. It MUST match `h-7` below. */
const ROW = 28;
/** Rows to draw above and below those in view. */
const SPARE = 5;

function address(url: string): [host: string, rest: string] {
  const [, host = "", rest = url] = /^[a-z]+:\/\/([^/?#]*)(.*)$/is.exec(url) ?? [];
  return [host, rest.slice(0, 500)];
}

const statusColor = (status: number): string => {
  if (status >= 500) return "text-err";
  if (status >= 400) return "text-warn";
  if (status >= 200 && status < 300) return "text-ok";
  return "text-ink-3";
};

const [onlyMatched, setOnlyMatched] = createSignal(false);

function Row(props: { request: Summary; at: number; of: number; rules: string[] }) {
  const { index, method, url, status, type, time } = props.request;
  const [host, rest] = address(url);
  const chosen = () => selected() === index;
  return (
    <div
      id={`request-${index}`}
      role="option"
      aria-selected={chosen()}
      aria-setsize={props.of}
      aria-posinset={props.at + 1}
      data-hint={props.rules.length ? `${url} · matched by ${props.rules.join(", ")}` : url}
      class="absolute inset-x-0 flex h-7 items-center gap-3 border-b border-line-soft px-3 font-mono text-[12px]"
      classList={{ "bg-select": chosen(), "hover:bg-hover": !chosen() }}
      style={{ top: `${props.at * ROW}px` }}
      onClick={() => openRequest(index)}
    >
      <span
        class="size-1.5 shrink-0"
        classList={{ "bg-warn": props.rules.length > 0 }}
        aria-hidden="true"
      />
      <span class="w-(--digits) shrink-0 text-right text-ink-3">{index}</span>
      <span class="w-[7ch] shrink-0 truncate text-ink-2">{method}</span>
      <span class={`w-[3ch] shrink-0 ${statusColor(status)}`}>{status || "–"}</span>
      <span class="min-w-0 flex-1 truncate">
        <span class="text-ink-3">{host}</span>
        {rest}
      </span>
      <Show when={props.rules[0]}>
        <span class="max-w-[35%] shrink-0 truncate text-label text-warn max-[600px]:hidden">
          <span class="sr-only">matched by </span>
          {props.rules[0]}
          {props.rules.length > 1 ? ` +${props.rules.length - 1}` : ""}
        </span>
      </Show>
      <span class="w-[11ch] shrink-0 truncate text-label text-ink-3 max-[1200px]:hidden">
        {type.replace(/^(application|text)\//, "")}
      </span>
      <span class="w-[7ch] shrink-0 text-right text-label text-ink-3 max-[600px]:hidden">
        {duration(time)}
      </span>
    </div>
  );
}

const NONE: string[] = [];

function Requests(props: { requests: Summary[]; matched: Map<number, string[]> }) {
  let list!: HTMLDivElement;
  const [scroll, setScroll] = createSignal(0);
  const [height, setHeight] = createSignal(0);

  const shown = createMemo(() =>
    onlyMatched() ? props.requests.filter(({ index }) => props.matched.has(index)) : props.requests,
  );
  const first = () => Math.max(0, Math.floor(scroll() / ROW) - SPARE);
  const rows = createMemo(() =>
    shown().slice(first(), Math.ceil((scroll() + height()) / ROW) + SPARE),
  );

  onMount(() => {
    const observer = new ResizeObserver(() => setHeight(list.clientHeight));
    observer.observe(list);
    onCleanup(() => observer.disconnect());
  });

  createEffect(() => {
    const row = shown().findIndex(({ index }) => index === selected());
    if (row < 0) return;
    const top = row * ROW;
    if (top < list.scrollTop) list.scrollTop = top;
    else if (top + ROW > list.scrollTop + list.clientHeight)
      list.scrollTop = top + ROW - list.clientHeight;
  });
  createEffect(
    on(
      () => props.requests,
      () => list.scrollTo(0, 0),
      { defer: true },
    ),
  );

  function onKeyDown(event: KeyboardEvent) {
    const at = shown().findIndex(({ index }) => index === selected());
    const last = shown().length - 1;
    const page = Math.max(1, Math.floor(height() / ROW) - 1);
    const to = {
      ArrowDown: at + 1,
      ArrowUp: at < 0 ? last : at - 1,
      PageDown: at + page,
      PageUp: at - page,
      Home: 0,
      End: last,
    }[event.key];
    const request = to === undefined ? undefined : shown()[Math.min(Math.max(to, 0), last)];
    if (!request) return;
    event.preventDefault();
    openRequest(request.index);
  }

  return (
    <div
      ref={list}
      role="listbox"
      tabIndex={0}
      aria-label="Requests"
      aria-activedescendant={selected() === undefined ? undefined : `request-${selected()}`}
      class="relative min-h-0 flex-1 overflow-x-hidden overflow-y-auto bg-well"
      style={{ "--digits": `${String(props.requests.length).length}ch` }}
      onScroll={() => setScroll(list.scrollTop)}
      onKeyDown={onKeyDown}
    >
      <div style={{ height: `${shown().length * ROW}px` }}>
        <For each={rows()}>
          {(request, at) => (
            <Row
              request={request}
              at={first() + at()}
              of={shown().length}
              rules={props.matched.get(request.index) ?? NONE}
            />
          )}
        </For>
      </div>
      <Show when={props.requests.length > 0 && shown().length === 0}>
        <p class="px-3 py-3 text-ink-2">No request matches the rules.</p>
      </Show>
    </div>
  );
}

export default function RecordingPane() {
  /** The names of the rules that matched, by request. */
  const matched = createMemo(() => {
    const names = new Map<number, string[]>();
    for (const { rule, entries } of result()?.report.matches ?? []) {
      for (const entry of entries) {
        const known = names.get(entry);
        if (known) known.push(rule);
        else names.set(entry, [rule]);
      }
    }
    return names;
  });

  return (
    <section
      aria-label="Recording"
      class="flex h-(--height) min-h-0 shrink-0 flex-col max-[900px]:h-[45%] max-[900px]:border-b max-[900px]:border-line"
    >
      <Header
        icon="archive"
        title="Recording"
        actions={
          <Toggle
            text="Only matches"
            label="Show only the requests that match"
            on={onlyMatched()}
            onClick={() => setOnlyMatched(!onlyMatched())}
          />
        }
      >
        <Show when={recording()}>
          {(open) => (
            <>
              <span class="truncate font-mono text-label text-ink">{open().name}</span>
              <span
                class="num shrink-0 text-micro text-ink-3"
                data-hint="Requests in the recording"
              >
                {count(open().requests.length)}
              </span>
            </>
          )}
        </Show>
      </Header>
      <Requests requests={recording()?.requests ?? []} matched={matched()} />
    </section>
  );
}
