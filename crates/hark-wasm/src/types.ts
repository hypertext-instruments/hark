/** Limits on what a scan may use. Reaching one is reported in `errors`. */
export interface Limits {
  /** The largest decoded body that a rule may read, in bytes. Default: 32 MB. */
  bodyBytes?: number;
  /** The most matches of one pattern in one entry. Default: 100,000. */
  matches?: number;
  /** The most steps for one rule on one item. Default: 10,000,000. */
  steps?: number;
  /** The deepest that loops may nest. Default: 4. */
  loopNesting?: number;
  /** The deepest that JSON may nest, at most 512. Default: 128. */
  jsonNesting?: number;
}

export interface CompileOptions {
  /** What to call the rules in messages. Includes are relative to it. Default: `rules.hark`. */
  name?: string;
  /**
   * Returns the text of a file that the rules include, or nothing if there is no such file.
   * It cannot be asynchronous, so fetch what may be needed first.
   */
  include?: (path: string) => string | null | undefined;
  /** How deeply files may include each other. Default: 16. */
  maxIncludeDepth?: number;
}

export type ExternalValue = string | number | boolean | (string | number | boolean)[];

export interface ScanOptions {
  /** Values for what the rules declare as `external`. */
  externals?: Record<string, ExternalValue>;
  /** Report a hash instead of the matched text for every pattern. */
  redactAll?: boolean;
  limits?: Limits;
}

/** A problem in a rule file. */
export interface Diagnostic {
  severity: "error" | "warning";
  message: string;
  /** How to fix it, if there is a likely fix. */
  help?: string;
  file: string;
  /** Lines and columns count from 1. Columns are in characters, as `[...line]` splits them. */
  line: number;
  column: number;
  /** Where the problem ends. The end column is just past the last character. */
  endLine: number;
  endColumn: number;
  /** The whole problem as text, with the line it is on. */
  text: string;
}

/** What `compile` and `format` throw when rules have errors. */
export interface RuleErrors extends Error {
  name: "RuleErrors";
  diagnostics: Diagnostic[];
}

export type Scope = "entry" | "page" | "log";

export interface PatternMatch {
  pattern: string;
  entry: number;
  target: string;
  /** In bytes, as is `length`. */
  offset: number;
  length: number;
  text: string;
  /** Present if the matched bytes are not text. */
  textEncoding?: "base64";
}

export interface Match {
  rule: string;
  scope: Scope;
  tags: string[];
  meta: Record<string, string | number | boolean>;
  entries: number[];
  /** The page's `id`, for a page rule. */
  page?: string;
  matches: PatternMatch[];
}

/** A rule that reached a limit, so that whether it matches is unknown. */
export interface RuleError {
  rule: string;
  scope: Scope;
  /** The index of the entry or page. For a `log` rule it is 0. */
  item: number;
  limit: keyof Limits;
  message: string;
}

export interface Report {
  matches: Match[];
  errors: RuleError[];
  /** Problems with parts of the HAR file. */
  warnings: { entry: number; message: string }[];
}

export interface External {
  name: string;
  type: "string" | "number" | "bool" | "list";
}
