// The top bar: the brand, the examples and links, and sharing and running at the right.

import { For, Show } from "solid-js";
import { EXAMPLES } from "../lib/examples.ts";
import { RUN_KEY } from "../lib/keys.ts";
import { engine, openExample, phase, run, share, stop } from "../stores/session.ts";
import { Button } from "./Controls.tsx";
import { pickFile } from "./Open.tsx";

/** The mark: an H whose bar is picked out. */
function Logo() {
  return (
    <svg width="20" height="20" viewBox="0 0 32 32" aria-hidden="true">
      <path d="M9 6v20M23 6v20" stroke="var(--color-ink)" stroke-width="2.5" />
      <path d="M12.5 16h7" stroke="var(--color-live)" stroke-width="3.5" />
    </svg>
  );
}

const GROUPS = [...new Set(EXAMPLES.map(({ group }) => group))];

function Examples() {
  const choose = (select: HTMLSelectElement) => {
    const example = EXAMPLES.find(({ title }) => title === select.value);
    // Back to the label, so that the same example can be chosen again.
    select.selectedIndex = 0;
    if (example) void openExample(example);
  };
  return (
    <select
      aria-label="Examples"
      data-hint="Rules to start from, with a recording to run them on. Undo brings your own back"
      class="h-7 max-w-full border border-line bg-well px-2 text-ui text-ink-2 hover:border-ink-4 hover:text-ink"
      onChange={(event) => choose(event.currentTarget)}
    >
      <option value="" selected disabled>
        Choose an example
      </option>
      <For each={GROUPS}>
        {(group) => (
          <optgroup label={group}>
            <For each={EXAMPLES.filter((example) => example.group === group)}>
              {({ title }) => <option>{title}</option>}
            </For>
          </optgroup>
        )}
      </For>
    </select>
  );
}

export default function TopBar() {
  return (
    // Below 900 px the middle takes a second row, so that running stays in reach.
    <header class="flex flex-wrap items-stretch border-b border-line bg-panel-2">
      <div class="flex h-[52px] shrink-0 items-center gap-3 border-r border-line px-4 max-[900px]:border-r-0">
        <Logo />
        <h1 class="font-mono text-label font-medium tracking-[0.32em] text-ink">
          HARK <span class="text-ink-3 max-[600px]:sr-only">PLAYGROUND</span>
        </h1>
      </div>

      <div class="flex min-w-0 items-center max-[900px]:order-last max-[900px]:h-11 max-[900px]:w-full max-[900px]:border-t max-[900px]:border-line">
        <div class="flex h-full min-w-0 items-center border-r border-line px-3">
          <Examples />
        </div>
        <nav class="flex shrink-0 items-center gap-4 px-4 text-ui text-ink-2">
          <a
            class="link"
            href="https://hypertext-instruments.github.io/hark/"
            data-hint="The guide to HARK: how to write rules, and what they can use"
          >
            Book
          </a>
          <a
            class="link"
            href="https://github.com/hypertext-instruments/hark"
            data-hint="The source of HARK and of this page"
          >
            GitHub
          </a>
        </nav>
      </div>

      <div class="ml-auto flex h-[52px] shrink-0 items-center gap-2 px-3">
        <Button icon="folder" hint="Open a HAR file, or a file of rules · O" onClick={pickFile}>
          Open
        </Button>
        <Button
          icon="link"
          hint="Copy a link to these rules. Your own recording is never part of it"
          onClick={() => void share()}
        >
          Share
        </Button>
        <Show
          when={phase() === "scanning"}
          fallback={
            <Button
              variant="accent"
              icon="play"
              disabled={engine() !== "ready"}
              hint={`Run the rules on the recording · ${RUN_KEY}`}
              onClick={() => void run()}
            >
              Run
            </Button>
          }
        >
          <Button icon="stop" hint="Stop the scan · Esc" onClick={stop}>
            Stop
          </Button>
        </Show>
      </div>
    </header>
  );
}
