import type { JSX } from "solid-js";
import Icon, { type IconName } from "./Icon.tsx";

/** The strip along the top of a pane: what it holds, facts about it, and its actions. */
export default function Header(props: {
  icon: IconName;
  title: string;
  children?: JSX.Element;
  actions?: JSX.Element;
}) {
  return (
    <div class="flex h-10 shrink-0 items-center gap-2 border-b border-line bg-panel-2 pr-1.5 pl-3">
      <Icon name={props.icon} size={14} class="text-ink-3" />
      <h2 class="label text-ink-2">{props.title}</h2>
      <div class="flex min-w-0 items-center gap-2">{props.children}</div>
      <div class="ml-auto flex shrink-0 items-center">{props.actions}</div>
    </div>
  );
}
