// Opening files, picked or dropped anywhere. They are read into the memory of the page only.

import { Show, createSignal, onCleanup } from "solid-js";
import { openFiles } from "../stores/session.ts";
import Icon from "./Icon.tsx";

/** Asks for files with the picker of the browser. */
export function pickFile(): void {
  const input = document.createElement("input");
  input.type = "file";
  input.accept = ".har,.hark,.json,application/json";
  input.addEventListener("change", () => void openFiles(input.files ?? []));
  input.click();
}

/** Opens files that are dropped anywhere on the page, which the browser would else go to. */
export function DropTarget() {
  const [over, setOver] = createSignal(false);
  let depth = 0;

  const files = (e: DragEvent) => !!e.dataTransfer?.types.includes("Files");
  const listeners: [string, (e: DragEvent) => void][] = [
    [
      "dragenter",
      (e) => {
        if (!files(e)) return;
        e.preventDefault();
        depth++;
        setOver(true);
      },
    ],
    [
      "dragover",
      (e) => {
        if (!files(e)) return;
        e.preventDefault();
        e.dataTransfer!.dropEffect = "copy";
      },
    ],
    [
      "dragleave",
      (e) => {
        if (!files(e)) return;
        depth = Math.max(0, depth - 1);
        if (!depth) setOver(false);
      },
    ],
    [
      "drop",
      (e) => {
        if (!files(e)) return;
        e.preventDefault();
        depth = 0;
        setOver(false);
        void openFiles([...e.dataTransfer!.files]);
      },
    ],
  ];
  for (const [type, fn] of listeners) window.addEventListener(type, fn as EventListener);
  onCleanup(() => {
    for (const [type, fn] of listeners) window.removeEventListener(type, fn as EventListener);
  });

  return (
    <Show when={over()}>
      <div class="pointer-events-none fixed inset-0 z-50 bg-void/80 p-6">
        <div class="flex size-full flex-col items-center justify-center border border-dashed border-live/60 bg-panel text-center">
          <div class="flex size-10 items-center justify-center border border-line text-ink-2">
            <Icon name="archive" size={18} />
          </div>
          <div class="mt-4 text-body font-medium text-ink">Drop to open</div>
          <div class="mt-1.5 max-w-md text-ui text-ink-2">
            A HAR file, or a file of rules. It is read in this browser, and not uploaded or saved.
          </div>
        </div>
      </div>
    </Show>
  );
}
