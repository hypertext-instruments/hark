const mac = /Mac|iPhone|iPad/.test(navigator.userAgent);

/** The names of the shortcuts, for hints. */
export const RUN_KEY = mac ? "⌘↵" : "Ctrl+Enter";
export const FORMAT_KEY = mac ? "⌘S" : "Ctrl+S";
