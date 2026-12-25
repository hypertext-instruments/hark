import { closeBrackets, closeBracketsKeymap } from "@codemirror/autocomplete";
import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
import { bracketMatching, indentOnInput, indentUnit } from "@codemirror/language";
import { type Diagnostic as Mark, lintGutter, setDiagnostics } from "@codemirror/lint";
import { highlightSelectionMatches, searchKeymap } from "@codemirror/search";
import { EditorState, type Text } from "@codemirror/state";
import {
  EditorView,
  drawSelection,
  highlightActiveLine,
  highlightActiveLineGutter,
  keymap,
  lineNumbers,
} from "@codemirror/view";
import type { Diagnostic } from "@hypertext-instruments/hark";
import { hark } from "./language.ts";

/** The position of a line and a column. HARK counts characters, and JavaScript UTF-16 units. */
export function position(text: Text, line: number, column: number): number {
  const { from, text: content } = text.line(Math.min(Math.max(line, 1), text.lines));
  return from + [...content].slice(0, column - 1).join("").length;
}

/** The look of what CodeMirror draws itself. */
const theme = EditorView.theme(
  {
    "&": { height: "100%", backgroundColor: "var(--color-well)", color: "var(--color-ink)" },
    "&.cm-focused": { outline: "none" },
    ".cm-scroller": { fontFamily: "var(--font-mono)", fontSize: "12px", lineHeight: "20px" },
    ".cm-content": { padding: "12px 0 48px", caretColor: "var(--color-ink)", userSelect: "text" },
    ".cm-line": { padding: "0 12px" },
    ".cm-cursor": { borderLeftColor: "var(--color-ink)" },
    ".cm-gutters": {
      backgroundColor: "var(--color-well)",
      borderRight: "1px solid var(--color-line-soft)",
      color: "var(--color-ink-3)",
    },
    ".cm-lineNumbers .cm-gutterElement": { padding: "0 8px 0 10px" },
    ".cm-activeLine": { backgroundColor: "color-mix(in oklab, var(--color-ink) 3%, transparent)" },
    ".cm-activeLineGutter": { backgroundColor: "transparent", color: "var(--color-ink)" },
    "&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-selectionBackground":
      { backgroundColor: "color-mix(in oklab, var(--color-focus) 28%, transparent)" },
    ".cm-selectionMatch": { backgroundColor: "var(--color-select)" },
    "&.cm-focused .cm-matchingBracket": {
      backgroundColor: "var(--color-select)",
      outline: "1px solid var(--color-ink-4)",
    },
    ".cm-searchMatch": {
      backgroundColor: "color-mix(in oklab, var(--color-warn) 25%, transparent)",
    },
    ".cm-searchMatch-selected": {
      backgroundColor: "color-mix(in oklab, var(--color-warn) 50%, transparent)",
    },
    ".cm-gutter-lint": { width: "10px" },
    ".cm-gutter-lint .cm-gutterElement": { padding: "7px 0 0 4px" },
    ".cm-lint-marker": { width: "6px", height: "6px", content: "none" },
    ".cm-lint-marker-error": { backgroundColor: "var(--color-err)" },
    ".cm-lint-marker-warning": { backgroundColor: "var(--color-warn)" },
    ".cm-lintRange-error, .cm-lintRange-warning": {
      backgroundImage: "none",
      textDecoration: "underline wavy var(--color-err)",
      textUnderlineOffset: "3px",
    },
    ".cm-lintRange-warning": { textDecorationColor: "var(--color-warn)" },
    ".cm-tooltip": {
      backgroundColor: "var(--color-panel-2)",
      border: "1px solid var(--color-line)",
      color: "var(--color-ink)",
    },
    ".cm-diagnostic": {
      padding: "6px 10px",
      borderLeft: "0",
      fontFamily: "var(--font-sans)",
      whiteSpace: "pre-wrap",
    },
    ".cm-panels": { backgroundColor: "var(--color-panel-2)", color: "var(--color-ink-2)" },
    ".cm-panels.cm-panels-bottom": { borderTop: "1px solid var(--color-line)" },
    ".cm-panel.cm-search": { padding: "8px 28px 8px 12px", fontFamily: "var(--font-sans)" },
    ".cm-panel.cm-search label": { fontSize: "11px" },
    ".cm-textfield": {
      backgroundColor: "var(--color-well)",
      border: "1px solid var(--color-line)",
      borderRadius: "0",
      fontSize: "12px",
    },
    ".cm-button": {
      backgroundImage: "none",
      backgroundColor: "var(--color-raised)",
      border: "1px solid var(--color-line)",
      borderRadius: "0",
      fontSize: "12px",
    },
    ".cm-button:hover": { backgroundColor: "var(--color-hover)" },
  },
  { dark: true },
);

interface Options {
  onChange: () => void;
  onRun: () => void;
  onFormat: () => void;
}

export class Editor {
  #view: EditorView;

  constructor({ onChange, onRun, onFormat }: Options) {
    const command = (run: () => void) => () => {
      run();
      return true;
    };
    this.#view = new EditorView({
      state: EditorState.create({
        extensions: [
          lineNumbers(),
          highlightActiveLineGutter(),
          highlightActiveLine(),
          history(),
          drawSelection(),
          indentUnit.of("  "),
          indentOnInput(),
          bracketMatching(),
          closeBrackets(),
          highlightSelectionMatches(),
          lintGutter(),
          hark,
          theme,
          keymap.of([
            { key: "Mod-Enter", run: command(onRun) },
            { key: "Mod-s", run: command(onFormat) },
            ...closeBracketsKeymap,
            ...defaultKeymap,
            ...searchKeymap,
            ...historyKeymap,
            indentWithTab,
          ]),
          EditorView.contentAttributes.of({ "aria-label": "HARK rules" }),
          EditorView.updateListener.of((update) => {
            if (update.docChanged) onChange();
          }),
        ],
      }),
    });
  }

  /** The element to put into the page. */
  get dom(): HTMLElement {
    return this.#view.dom;
  }

  get rules(): string {
    return this.#view.state.doc.toString();
  }

  /** Replaces the rules. Undo brings the old ones back. */
  replace(rules: string): void {
    const { state } = this.#view;
    if (rules === this.rules) return;
    const cursor = Math.min(state.selection.main.head, rules.length);
    this.#view.dispatch({
      changes: { from: 0, to: state.doc.length, insert: rules },
      selection: { anchor: cursor },
    });
  }

  mark(problems: Diagnostic[]): void {
    const { state } = this.#view;
    const marks = problems.map((problem): Mark => {
      const from = position(state.doc, problem.line, problem.column);
      const to = position(state.doc, problem.endLine, problem.endColumn);
      const message = [problem.message, problem.help && `Help: ${problem.help}`];
      return {
        from,
        to: Math.max(from, to),
        severity: problem.severity,
        message: message.filter(Boolean).join("\n"),
      };
    });
    this.#view.dispatch(setDiagnostics(state, marks));
  }

  /** Puts the cursor on a problem. */
  go({ line, column }: Diagnostic): void {
    const anchor = position(this.#view.state.doc, line, column);
    this.#view.dispatch({ selection: { anchor }, scrollIntoView: true });
    this.#view.focus();
  }
}
