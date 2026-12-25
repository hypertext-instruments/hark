import type { Report } from "@hypertext-instruments/hark";

/** The most places to send to the page. More would take long to copy, and nobody reads them. */
export const MAX_PLACES = 200_000;

/** Leaves out the places after the first `max`, and counts them. The matches all stay. */
export function trim(report: Report, max = MAX_PLACES): { report: Report; left: number } {
  let room = max;
  let left = 0;
  const matches = report.matches.map((match) => {
    const places = match.matches.length;
    const kept = Math.min(places, room);
    room -= kept;
    left += places - kept;
    return kept === places ? match : { ...match, matches: match.matches.slice(0, kept) };
  });
  return { report: { ...report, matches }, left };
}
