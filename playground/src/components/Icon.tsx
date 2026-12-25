// Icons drawn on a 16 px grid with 1.5 px square-capped strokes. Filled shapes spread
// FILLED. Add new icons here in the same hand: straight lines, miter joins, no rounding.

import type { JSX } from "solid-js";

const FILLED = { fill: "currentColor", stroke: "none" } as const;

const PATHS = {
  close: () => <path d="M4 4l8 8M12 4l-8 8" />,
  stop: () => <path {...FILLED} d="M4 4h8v8H4z" />,
  check: () => <path d="M3 8.5l3 3 7-7" />,
  search: () => (
    <>
      <circle cx="7" cy="7" r="4.25" />
      <path d="M10.25 10.25L14 14" />
    </>
  ),
  link: () => (
    <path d="M6.5 9.5l3-3M7 4.75l1.25-1.25a2.65 2.65 0 0 1 3.75 3.75L10.75 8.5M9 11.25L7.75 12.5A2.65 2.65 0 0 1 4 8.75L5.25 7.5" />
  ),
  external: () => <path d="M9 2.5h4.5V7M13.5 2.5L7.5 8.5M11.5 9.5v4h-9v-9h4" />,
  refresh: () => <path d="M13.25 8a5.25 5.25 0 1 1-1.55-3.7M13.25 2.25v2.5h-2.5" />,
  folder: () => <path d="M1.75 3.25h4.5l1.5 1.5h6.5v8.5H1.75z" />,
  archive: () => <path d="M1.75 2.75h12.5v3H1.75zM2.75 5.75v7.5h10.5v-7.5M6.25 8.5h3.5" />,
  note: () => <path d="M3 2h7l3 3v9H3zM10 2v3h3M5.5 8h5M5.5 10.5h5" />,
  filter: () => <path d="M2 3h12l-4.5 5.25v4.5l-3-1.5v-3z" />,
  /** Center on something. */
  locate: () => (
    <>
      <circle cx="8" cy="8" r="4.25" />
      <path d="M8 1.5v2.25M8 12.25v2.25M1.5 8h2.25M12.25 8h2.25" />
    </>
  ),
  play: () => <path {...FILLED} d="M4.5 2.75v10.5L13 8z" />,
  shield: () => (
    <path d="M8 1.75l5.25 2v4c0 3.25-2.25 5.25-5.25 6.5-3-1.25-5.25-3.25-5.25-6.5v-4zM5.75 8l1.5 1.5 3-3" />
  ),
  code: () => <path d="M5.5 4L2 8l3.5 4M10.5 4L14 8l-3.5 4M9 2.5l-2 11" />,
} satisfies Record<string, () => JSX.Element>;

export type IconName = keyof typeof PATHS;

export default function Icon(props: { name: IconName; size?: number; class?: string }) {
  return (
    <svg
      width={props.size ?? 16}
      height={props.size ?? 16}
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      stroke-width="1.5"
      stroke-linecap="square"
      stroke-linejoin="miter"
      class={`shrink-0 ${props.class ?? ""}`}
      aria-hidden="true"
    >
      {PATHS[props.name]()}
    </svg>
  );
}
