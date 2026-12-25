// The status bar: transient messages and hover hints.

import { createSignal } from "solid-js";
import { reason } from "../lib/format.ts";

export type MessageKind = "info" | "ok" | "warn" | "error";

export interface Message {
  id: number;
  text: string;
  kind: MessageKind;
}

const MESSAGE_MS = 4500;

const [message, setMessage] = createSignal<Message | null>(null);
const [hint, setHint] = createSignal<string | null>(null);

export { hint, message };

let nextId = 0;

/** Show `text` in the status bar for a few seconds. */
export function notify(text: string, kind: MessageKind = "info") {
  const id = ++nextId;
  setMessage({ id, text, kind });
  setTimeout(() => {
    if (message()?.id === id) setMessage(null);
  }, MESSAGE_MS);
}

/** Report a failed action with the reason. */
export function notifyError(action: string, error: unknown) {
  notify(`${action}: ${reason(error)}`, "error");
}

/** Shows the `data-hint` of what the pointer is over or the keyboard is on. */
export function installHints() {
  const follow = ({ target }: Event) => {
    const control = target instanceof Element ? target.closest("[data-hint]") : null;
    setHint(control?.getAttribute("data-hint") ?? null);
  };
  document.addEventListener("pointerover", follow);
  document.addEventListener("focusin", follow);
  document.documentElement.addEventListener("pointerleave", () => setHint(null));
}
