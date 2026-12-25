// The rules: the editor, and the problems that HARK finds in them.

import { For, Show } from "solid-js";
import { plural } from "../lib/format.ts";
import { FORMAT_KEY } from "../lib/keys.ts";
import { editor, formatRules, problems, replaced, setReplaced } from "../stores/session.ts";
import { TextButton } from "./Controls.tsx";
import Header from "./Header.tsx";

/** Offers the user's own rules, which a link has replaced. */
function LinkNotice() {
  const restore = () => {
    editor.replace(replaced() ?? "");
    setReplaced(undefined);
  };
  return (
    <div class="flex shrink-0 flex-wrap items-center border-b border-warn/40 bg-warn/5 pr-1.5 pl-3">
      <span class="mr-2 size-1.5 shrink-0 bg-warn" />
      <span class="mr-auto py-2 text-label text-ink">These rules came with the link</span>
      <TextButton
        text="Back to my rules"
        hint="Show the rules you had here before you opened the link"
        onClick={restore}
      />
      <TextButton
        text="Keep these"
        hint="Your own rules stay saved until you edit these"
        onClick={() => setReplaced(undefined)}
      />
    </div>
  );
}

function Problems() {
  return (
    <ul
      aria-label="Problems"
      class="max-h-[40%] shrink-0 overflow-y-auto border-t border-line bg-panel"
    >
      <For each={problems()}>
        {(problem) => (
          <li class="border-line-soft not-first:border-t">
            <button
              type="button"
              data-hint="Go to it in the rules"
              class="flex w-full items-baseline gap-2.5 px-3 py-1.5 text-left hover:bg-hover"
              onClick={() => editor.go(problem)}
            >
              <span
                class="size-1.5 shrink-0 -translate-y-px"
                classList={{
                  "bg-err": problem.severity === "error",
                  "bg-warn": problem.severity === "warning",
                }}
              />
              <span class="num shrink-0 text-label text-ink-3">
                <span class="sr-only">{problem.severity} at </span>
                {problem.line}:{problem.column}
              </span>
              <span class="min-w-0 wrap-anywhere">
                {problem.message}
                <Show when={problem.help}>
                  <span class="block text-ink-2">{problem.help}</span>
                </Show>
              </span>
            </button>
          </li>
        )}
      </For>
    </ul>
  );
}

export default function RulesPane() {
  const count = (severity: "error" | "warning") =>
    problems().filter((problem) => problem.severity === severity).length;
  return (
    <section
      aria-label="Rules"
      class="flex min-h-0 w-(--width) shrink-0 flex-col max-[900px]:h-[60%] max-[900px]:w-full max-[900px]:border-b max-[900px]:border-line"
    >
      <Header
        icon="code"
        title="Rules"
        actions={
          <TextButton
            text="Format"
            hint={`Format the rules · ${FORMAT_KEY}`}
            onClick={() => void formatRules()}
          />
        }
      >
        <Show when={count("error")}>
          {(errors) => <span class="tag border-err/40 text-err">{plural(errors(), "error")}</span>}
        </Show>
        <Show when={count("warning")}>
          {(warnings) => (
            <span class="tag border-warn/40 text-warn">{plural(warnings(), "warning")}</span>
          )}
        </Show>
      </Header>
      <Show when={replaced() !== undefined}>
        <LinkNotice />
      </Show>
      <div class="min-h-0 flex-1" ref={(element) => element.append(editor.dom)} />
      <Show when={problems().length > 0}>
        <Problems />
      </Show>
    </section>
  );
}
