// What the page and its workers say to each other.

import type { Diagnostic, Report } from "@hypertext-instruments/hark";
import type { Section, Place, Summary } from "./har.ts";

export interface ScanResult {
  report: Report;
  /** How many places are not in the report, because there were too many. */
  left: number;
  /** In milliseconds. */
  time: number;
}

export interface Requests {
  /** The problems of the rules. */
  check: { ask: { rules: string }; answer: Diagnostic[] };
  format: { ask: { rules: string }; answer: string };
  /** Reads a recording, which later requests are about. */
  open: { ask: { recording: Blob }; answer: Summary[] };
  /** The places of one entry, and those of `targets` that are not in the usual sections. */
  entry: {
    ask: { index: number; targets: string[] };
    answer: { sections: Section[]; others: Place[] };
  };
  /** Runs the rules over a recording. It is left out if it is the one of the last scan. */
  scan: { ask: { rules: string; recording?: Blob }; answer: ScanResult };
}

export type Kind = keyof Requests;

export type Call = { [K in Kind]: { id: number; kind: K; ask: Requests[K]["ask"] } }[Kind];

export type Reply = { id: number } & ({ answer: unknown } | { error: string });
