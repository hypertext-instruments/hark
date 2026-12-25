// The request that is open, with the text that matched marked in it.

import {
  For,
  type JSX,
  Match,
  Show,
  Switch,
  createEffect,
  createMemo,
  createSignal,
  on,
  onCleanup,
} from "solid-js";
import { type Detail, arrange, matchesIn } from "../lib/detail.ts";
import { count } from "../lib/format.ts";
import type { Place } from "../lib/har.ts";
import { type Space, jsonSpaces } from "../lib/json.ts";
import type { Requests } from "../lib/protocol.ts";
import { type Range, segments } from "../lib/segments.ts";
import { fail, focus, result, tools } from "../stores/session.ts";
import { Toggle } from "./Controls.tsx";

/** The most matches to list whose place is not known. */
const ELSEWHERE = 100;
const NONE: Range[] = [];

/** Whether to lay out JSON. Patterns search it as it was recorded, so that is the default. */
const [pretty, setPretty] = createSignal(false);

const known = new WeakMap<Place, { spaces: Space[] | undefined }>();

/** The layout of a place that is JSON. */
function layout(place: Place): Space[] | undefined {
  const entry = known.get(place) ?? { spaces: jsonSpaces(place.bytes) };
  known.set(place, entry);
  return entry.spaces;
}

const TEXT = "evidence px-3 text-[12px] leading-5 whitespace-pre-wrap text-ink";

function PlaceText(props: { place: Place; ranges: Range[]; focus?: number | undefined }) {
  const [all, setAll] = createSignal(false);
  const pieces = createMemo(() =>
    segments(props.place.bytes, props.ranges, all(), pretty() ? layout(props.place) : undefined),
  );
  /** The piece that holds the match to scroll to. */
  const focused = createMemo(() => {
    const { focus } = props;
    if (focus === undefined) return undefined;
    return pieces().findLast((piece) => piece.kind === "match" && piece.offset <= focus);
  });
  return (
    <div class="py-0.5">
      <Show when={props.place.label}>
        <div class="px-3 text-label text-ink-3">{props.place.label}</div>
      </Show>
      <pre
        class={TEXT}
        // A header that wraps goes on further in, so that its name stands out.
        classList={{ "pl-7 -indent-4": /\.headers\[\d+\]$/.test(props.place.target) }}
      >
        <For each={pieces()}>
          {(piece) => (
            <Switch>
              <Match when={piece.kind === "text" && piece}>{(text) => text().text}</Match>
              <Match when={piece.kind === "match" && piece}>
                {(match) => (
                  <mark
                    data-focus={focused() === piece ? "" : undefined}
                    classList={{
                      "bg-warn text-void": focused() === piece,
                      "bg-warn/25 text-ink underline decoration-warn underline-offset-3":
                        focused() !== piece,
                    }}
                  >
                    {match().text || "·"}
                  </mark>
                )}
              </Match>
              <Match when={piece.kind === "gap" && piece}>
                {(gap) => (
                  <button
                    type="button"
                    class="my-1 block border border-dashed border-line px-2 py-0.5 indent-0 font-sans text-label text-ink-2 hover:border-ink-4 hover:text-ink"
                    onClick={() => setAll(true)}
                  >
                    {count(gap().bytes)} more bytes – show all
                  </button>
                )}
              </Match>
            </Switch>
          )}
        </For>
      </pre>
    </div>
  );
}

function Part(props: { title: string; places: Place[]; children: JSX.Element }) {
  return (
    <section class="border-line-soft not-first:border-t">
      <h3 class="label sticky top-0 z-1 flex h-7 items-center border-b border-line-soft bg-panel px-3">
        {props.title}
        <Show when={props.places.some(layout)}>
          <Toggle
            class="-mr-1.5 ml-auto"
            text="Pretty"
            label="Lay out JSON"
            hint="Add line breaks and spaces to JSON. Patterns search it without them, as it was recorded"
            on={pretty()}
            onClick={() => setPretty(!pretty())}
          />
        </Show>
      </h3>
      <div class="py-1.5">{props.children}</div>
    </section>
  );
}

function Places(props: { places: Place[]; detail: Detail }) {
  const focused = () => props.detail.focused;
  return (
    <For each={props.places}>
      {(place) => (
        <PlaceText
          place={place}
          ranges={props.detail.ranges.get(place) ?? NONE}
          focus={focused()?.place === place ? focused()?.offset : undefined}
        />
      )}
    </For>
  );
}

type Entry = Requests["entry"]["answer"] & { index: number };

export default function Request(props: { index: number; scroller: HTMLElement }) {
  const [entry, setEntry] = createSignal<Entry>();
  const found = createMemo(() => matchesIn(result()?.report, props.index));
  const targets = createMemo(() => [...new Set(found().map(({ target }) => target))], undefined, {
    equals: (a, b) => a.join("\n") === b.join("\n"),
  });

  createEffect(() => {
    const { index } = props;
    let current = true;
    onCleanup(() => (current = false));
    tools.call("entry", { index, targets: targets() }).then(
      (answer) => current && setEntry({ ...answer, index }),
      (error: unknown) => current && fail(error),
    );
  });

  /** The last request stays until the next one is there. */
  const detail = createMemo<Detail | undefined>((last) => {
    const known = entry();
    return known?.index === props.index ? arrange(known, found(), focus()) : last;
  });

  // Goes to the match, once for each time that one is chosen. Later scans do not move the view.
  let gone: unknown;
  createEffect(() => {
    const to = focus() ?? props.index;
    if (!detail() || entry()?.index !== props.index || gone === to) return;
    gone = to;
    const mark = props.scroller.querySelector("[data-focus]");
    if (mark) mark.scrollIntoView({ block: "center" });
    else props.scroller.scrollTop = 0;
  });

  // The other layout moves the match.
  createEffect(
    on(
      pretty,
      () => props.scroller.querySelector("[data-focus]")?.scrollIntoView({ block: "center" }),
      { defer: true },
    ),
  );

  return (
    <Show when={detail()}>
      {(detail) => (
        <>
          <Show when={detail().others.length + detail().elsewhere.length > 0}>
            <Part title="Also matched" places={detail().others}>
              <Places places={detail().others} detail={detail()} />
              <For each={detail().elsewhere.slice(0, ELSEWHERE)}>
                {({ target, text }) => (
                  <div class="py-0.5">
                    <div class="px-3 text-label text-ink-3">{target}</div>
                    <pre class={TEXT}>{text}</pre>
                  </div>
                )}
              </For>
            </Part>
          </Show>
          <For each={detail().sections}>
            {({ title, places }) => (
              <Part title={title} places={places}>
                <Places places={places} detail={detail()} />
              </Part>
            )}
          </For>
        </>
      )}
    </Show>
  );
}
