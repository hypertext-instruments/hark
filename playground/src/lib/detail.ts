// Puts the matches of a request on the places they are in.

import type { PatternMatch, Report } from "@hypertext-instruments/hark";
import { type Place, type Section, locate } from "./har.ts";
import type { Range } from "./segments.ts";

/** The most matches to mark in one place. */
const MARKS = 1000;

export interface Detail {
  sections: Section[];
  /** Places outside the sections that have a match. */
  others: Place[];
  /** Matches in places whose text is not known. */
  elsewhere: PatternMatch[];
  ranges: Map<Place, Range[]>;
  /** Where the match to scroll to is. */
  focused?: { place: Place; offset: number } | undefined;
}

/** The matches in one request. */
export const matchesIn = (report: Report | undefined, entry: number): PatternMatch[] =>
  report?.matches.flatMap(({ matches }) => matches.filter((match) => match.entry === entry)) ?? [];

/** Whether two matches, which can be of different scans, are in the same place. */
const same = (a: PatternMatch, b: PatternMatch | undefined): boolean =>
  a.offset === b?.offset &&
  a.length === b.length &&
  a.target === b.target &&
  a.entry === b.entry &&
  a.pattern === b.pattern;

export function arrange(
  { sections, others }: { sections: Section[]; others: Place[] },
  found: PatternMatch[],
  focus?: PatternMatch,
): Detail {
  const usual = sections.flatMap(({ places }) => places);
  const targets = new Set(usual.map(({ target }) => target));
  const detail: Detail = {
    sections,
    // A header's value is shown in the header.
    others: others.filter(
      ({ target }) => !targets.has(target) && !targets.has(target.replace(/\.value$/, "")),
    ),
    elsewhere: [],
    ranges: new Map(),
  };
  for (const match of found) {
    const at = locate(usual, match) ?? locate(others, match);
    if (!at) {
      detail.elsewhere.push(match);
      continue;
    }
    const focused = same(match, focus);
    const ranges = detail.ranges.get(at.place) ?? [];
    detail.ranges.set(at.place, ranges);
    if (ranges.length < MARKS || focused) ranges.push({ offset: at.offset, length: match.length });
    if (focused) detail.focused = at;
  }
  return detail;
}
