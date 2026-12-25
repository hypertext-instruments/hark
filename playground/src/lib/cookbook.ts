/** The rules in a page of the book's cookbook, as one file. */
export function recipes(page: string): string {
  const blocks = [...page.matchAll(/^```hark,recipe\n(.*?)^```$/gms)];
  return blocks.map(([, rules]) => rules!.trim()).join("\n\n") + "\n";
}
