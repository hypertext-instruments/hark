// Display formatting.

const numberFormat = new Intl.NumberFormat("en-US");

/** An integer with thousands separators. */
export const count = (n: number) => numberFormat.format(n);

/** `1 request`, `12 requests`. */
export function plural(n: number, noun: string, nouns = `${noun}s`): string {
  return `${count(n)} ${n === 1 ? noun : nouns}`;
}

/** A duration in milliseconds: `48 ms`, `1.24 s`, `38.5 s`. */
export function duration(n: number): string {
  if (n < 0 || !Number.isFinite(n)) return "—";
  if (n < 1000) return `${Math.round(n)} ms`;
  if (n < 10000) return `${(n / 1000).toFixed(2)} s`;
  return `${(n / 1000).toFixed(1)} s`;
}

/** The message of a thrown value. */
export const reason = (error: unknown) => (error instanceof Error ? error.message : String(error));
