// Buttons, toggles and choices.

import { For, type JSX, Show, splitProps } from "solid-js";
import Icon, { type IconName } from "./Icon.tsx";

type ButtonProps = JSX.ButtonHTMLAttributes<HTMLButtonElement> & {
  icon?: IconName;
  variant?: "default" | "accent" | "ghost";
  hint?: string;
};

export function Button(props: ButtonProps) {
  const [local, rest] = splitProps(props, ["icon", "variant", "hint", "class", "children"]);
  return (
    <button
      type="button"
      data-hint={local.hint}
      class={`inline-flex h-7 items-center gap-2 px-3 text-ui font-medium whitespace-nowrap transition-colors disabled:opacity-40 ${local.class ?? ""}`}
      classList={{
        "bg-raised text-ink border border-line hover:bg-hover hover:border-ink-4":
          (local.variant ?? "default") === "default",
        "bg-live text-void hover:brightness-110": local.variant === "accent",
        "text-ink-2 hover:text-ink hover:bg-hover": local.variant === "ghost",
      }}
      {...rest}
    >
      <Show when={local.icon}>{(name) => <Icon name={name()} size={14} />}</Show>
      {local.children}
    </button>
  );
}

type IconButtonProps = JSX.ButtonHTMLAttributes<HTMLButtonElement> & {
  icon: IconName;
  label: string;
  hint?: string;
  size?: number;
};

export function IconButton(props: IconButtonProps) {
  const [local, rest] = splitProps(props, ["icon", "label", "hint", "size", "class"]);
  return (
    <button
      type="button"
      aria-label={local.label}
      data-hint={local.hint ?? local.label}
      class={`inline-flex size-7 items-center justify-center text-ink-2 transition-colors hover:text-ink hover:bg-hover disabled:opacity-40 ${local.class ?? ""}`}
      {...rest}
    >
      <Icon name={local.icon} size={local.size ?? 16} />
    </button>
  );
}

type ToggleProps = Omit<JSX.ButtonHTMLAttributes<HTMLButtonElement>, "onChange"> & {
  on: boolean;
  icon?: IconName;
  label: string;
  hint?: string;
  /** Text shown beside or instead of the icon. */
  text?: string;
};

/** A latching button that lights up in the live color when on. */
export function Toggle(props: ToggleProps) {
  const [local, rest] = splitProps(props, ["on", "icon", "label", "hint", "text", "class"]);
  return (
    <button
      type="button"
      aria-pressed={local.on}
      aria-label={local.label}
      data-hint={local.hint ?? local.label}
      class={`relative inline-flex h-7 min-w-7 items-center justify-center gap-1.5 border transition-colors disabled:pointer-events-none disabled:opacity-40 ${local.class ?? ""}`}
      classList={{
        "border-transparent text-ink-3 hover:text-ink hover:bg-hover": !local.on,
        "border-live/40 bg-live/15 text-live": local.on,
        "px-2": !!local.text,
      }}
      {...rest}
    >
      <Show when={local.icon}>{(name) => <Icon name={name()} size={15} />}</Show>
      <Show when={local.text}>
        <span class="font-mono text-micro uppercase tracking-wider">{local.text}</span>
      </Show>
    </button>
  );
}

/** A small action in the header of a pane. */
export function TextButton(props: { text: string; hint: string; onClick: () => void }) {
  return (
    <button
      type="button"
      data-hint={props.hint}
      class="h-7 px-2 font-mono text-micro uppercase tracking-wider text-ink-3 transition-colors hover:bg-hover hover:text-ink"
      onClick={() => props.onClick()}
    >
      {props.text}
    </button>
  );
}

/** A row of mutually exclusive options. */
export function Segmented<T extends string | number>(props: {
  options: readonly T[];
  value: T;
  onChange: (value: T) => void;
  format?: (value: T) => string;
  disabled?: (value: T) => boolean;
  label: string;
  hint?: string;
}) {
  return (
    <div
      role="radiogroup"
      aria-label={props.label}
      data-hint={props.hint ?? props.label}
      class="inline-flex border border-line bg-well"
    >
      <For each={props.options}>
        {(option) => (
          <button
            type="button"
            role="radio"
            aria-checked={props.value === option}
            disabled={props.disabled?.(option)}
            class="h-6 px-2 font-mono text-micro uppercase tracking-wider transition-colors disabled:pointer-events-none disabled:opacity-40 not-first:border-l not-first:border-line"
            classList={{
              "bg-live/15 text-live": props.value === option,
              "text-ink-3 hover:text-ink hover:bg-hover": props.value !== option,
            }}
            onClick={() => props.onChange(option)}
          >
            {props.format ? props.format(option) : String(option)}
          </button>
        )}
      </For>
    </div>
  );
}
