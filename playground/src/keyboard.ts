// The shortcuts of the page. The editor has the first two as well.

import { pickFile } from "./components/Open.tsx";
import { formatRules, phase, run, stop } from "./stores/session.ts";

const TYPING = "input, textarea, select, [contenteditable]";

export function installShortcuts(): () => void {
  const onKey = (event: KeyboardEvent) => {
    if (event.defaultPrevented || event.isComposing || event.altKey) return;
    const command = event.metaKey || event.ctrlKey;
    const typing = event.target instanceof Element && event.target.closest(TYPING);
    const key = event.key.toLowerCase();
    if (command && key === "enter") void run();
    else if (command && key === "s") void formatRules();
    else if (key === "escape" && phase() === "scanning") stop();
    else if (key === "o" && !command && !typing) pickFile();
    else return;
    event.preventDefault();
  };
  addEventListener("keydown", onKey);
  return () => removeEventListener("keydown", onKey);
}
