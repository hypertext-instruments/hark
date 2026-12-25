// What stays in the browser: the rules, and which example recording was open. The user's own
// recording can hold passwords, so nothing about it is ever kept.

const RULES = "hark-playground:rules";
const EXAMPLE = "hark-playground:example";

// Storage can be turned off in the browser. The playground works without it.

function load(key: string): string | undefined {
  try {
    return localStorage.getItem(key) ?? undefined;
  } catch {
    return undefined;
  }
}

function save(key: string, value: string): void {
  try {
    localStorage.setItem(key, value);
  } catch {
    // Nothing is lost while the page is open.
  }
}

export const loadRules = () => load(RULES);
export const saveRules = (rules: string) => save(RULES, rules);
export const loadExample = () => load(EXAMPLE);
export const saveExample = (id: string) => save(EXAMPLE, id);
