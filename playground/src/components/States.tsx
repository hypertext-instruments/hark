// Empty and error states.

import { type JSX, Show } from "solid-js";
import { Button } from "./Controls.tsx";
import Icon, { type IconName } from "./Icon.tsx";

export function Empty(props: {
  icon: IconName;
  title: string;
  children?: JSX.Element;
  class?: string;
}) {
  return (
    <div
      class={`mx-8 my-6 flex flex-col items-center border border-dashed border-line px-8 py-16 text-center ${props.class ?? ""}`}
    >
      <div class="flex size-10 items-center justify-center border border-line text-ink-3">
        <Icon name={props.icon} size={18} />
      </div>
      <div class="mt-4 text-body font-medium text-ink">{props.title}</div>
      <Show when={props.children}>
        <div class="mt-1.5 max-w-md text-ui text-ink-2">{props.children}</div>
      </Show>
    </div>
  );
}

export function ErrorPanel(props: {
  title: string;
  error: string;
  retry?: () => void;
  /** Actions after the message, such as a way to the cause. */
  children?: JSX.Element;
}) {
  return (
    <div class="mx-8 my-10 border border-err/40 bg-err/5">
      <div class="flex h-8 items-center gap-2 border-b border-err/30 px-4">
        <span class="size-1.5 bg-err" />
        <span class="label text-err">{props.title}</span>
      </div>
      <div class="px-4 py-5">
        <div class="evidence text-body whitespace-pre-wrap text-ink">{props.error}</div>
        <Show when={props.retry}>
          <Button class="mt-4" icon="refresh" onClick={() => props.retry?.()}>
            Retry
          </Button>
        </Show>
        {props.children}
      </div>
    </div>
  );
}
