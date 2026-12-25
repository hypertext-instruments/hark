// The status bar: a message for a few seconds, else the hint of what the pointer is over. At the
// right, the last scan, HARK itself, and where the recording goes.

import { Show } from "solid-js";
import { version } from "../../../crates/hark-wasm/pkg/package.json";
import { duration, plural } from "../lib/format.ts";
import { engine, phase, recording, result } from "../stores/session.ts";
import { hint, message } from "../stores/status.ts";
import Icon from "./Icon.tsx";

const KIND_COLOR = {
  info: "bg-ink-2",
  ok: "bg-ok",
  warn: "bg-warn",
  error: "bg-err",
} as const;

const ENGINE = {
  loading: { text: "LOADING", class: "text-ink-3", dot: "bg-ink-3 animate-blink" },
  ready: { text: "READY", class: "text-ink-3", dot: "bg-ok" },
  failed: { text: "FAILED", class: "text-err", dot: "bg-err" },
} as const;

export default function StatusBar() {
  const summary = () => {
    const found = result();
    const requests = recording()?.requests.length;
    if (!found || requests === undefined || phase() !== "done") return undefined;
    const time = duration(Math.max(found.time, 1));
    return `${plural(found.report.matches.length, "match", "matches")} · ${plural(requests, "request")} · ${time}`;
  };
  return (
    <footer class="flex h-6 items-center gap-4 border-t border-line bg-panel-2 px-3 text-label">
      <div class="flex min-w-0 flex-1 items-center gap-2">
        <span class="flex min-w-0 items-center gap-2" role="status">
          <Show when={message()}>
            {(shown) => (
              <>
                <span class={`size-1.5 shrink-0 ${KIND_COLOR[shown().kind]}`} />
                <span class="truncate text-ink">{shown().text}</span>
              </>
            )}
          </Show>
        </span>
        <Show when={!message()}>
          <span class="truncate text-ink-3">{hint() ?? ""}</span>
        </Show>
      </div>

      <Show when={summary()}>
        {(text) => (
          <>
            <span
              class="num shrink-0 text-micro text-ink-3 uppercase max-[600px]:hidden"
              data-hint="The last scan: what it found, how much it searched, and how long it took"
            >
              {text()}
            </span>
            <span class="h-3 w-px shrink-0 bg-line max-[600px]:hidden" />
          </>
        )}
      </Show>

      <span
        class={`flex shrink-0 items-center gap-1.5 font-mono text-micro tracking-wider max-[600px]:hidden ${ENGINE[engine()].class}`}
        data-hint="HARK, compiled to WebAssembly and run in this browser"
      >
        <span class={`size-1.5 ${ENGINE[engine()].dot}`} />
        HARK {version} {ENGINE[engine()].text}
      </span>
      <span class="h-3 w-px shrink-0 bg-line max-[600px]:hidden" />
      <span
        class="flex shrink-0 items-center gap-1.5 font-mono text-micro tracking-wider text-ok"
        data-hint="Everything runs in your browser. Your recording is not uploaded or saved"
      >
        <Icon name="shield" size={11} />
        LOCAL
      </span>
      <a
        href="./licenses.txt"
        class="link shrink-0 font-mono text-micro tracking-wider text-ink-3"
        data-hint="The licenses of what this page is made of"
      >
        LICENSES
      </a>
    </footer>
  );
}
