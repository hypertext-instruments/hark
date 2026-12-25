import { Index, type JSX, Show, createSignal } from "solid-js";
import { count } from "../lib/format.ts";

/** How many more items each "Show more" brings. */
const PAGE = 100;

/** A long list that grows on request, so that a rule that matches everything does not freeze it. */
export default function Paged<T>(props: {
  items: T[];
  /** How many to show at first. */
  size: number;
  noun: string;
  children: (item: () => T) => JSX.Element;
}) {
  const [shown, setShown] = createSignal(props.size);
  const rest = () => props.items.length - shown();
  return (
    <>
      <Index each={props.items.slice(0, shown())}>{(item) => props.children(item)}</Index>
      <Show when={rest() > 0}>
        <button
          type="button"
          class="block w-full px-3 py-2 text-left text-label text-ink-2 hover:bg-hover hover:text-ink"
          onClick={() => setShown(shown() + PAGE)}
        >
          Show more of the {count(rest())} other {props.noun}
        </button>
      </Show>
    </>
  );
}
