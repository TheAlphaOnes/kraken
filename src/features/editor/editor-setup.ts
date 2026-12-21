import { acceptCompletion, closeBrackets, closeBracketsKeymap, completionKeymap } from "@codemirror/autocomplete";
import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
import {
  HighlightStyle,
  bracketMatching,
  codeFolding,
  foldGutter,
  foldKeymap,
  indentOnInput,
  indentUnit,
  syntaxHighlighting,
} from "@codemirror/language";
import { highlightSelectionMatches, search, searchKeymap } from "@codemirror/search";
import { Compartment, EditorState, type Extension, type Text } from "@codemirror/state";
import {
  EditorView,
  crosshairCursor,
  drawSelection,
  dropCursor,
  highlightActiveLine,
  highlightActiveLineGutter,
  highlightSpecialChars,
  keymap,
  lineNumbers,
  rectangularSelection,
  scrollPastEnd,
  tooltips,
} from "@codemirror/view";
import { tags as t } from "@lezer/highlight";
import { completion } from "./completion";
import { languageOf } from "./language-of";

/** The tabs and the bottom bar cover this much of the view. */
const COVERED_BELOW = 112;

const language = new Compartment();
const wrapping = new Compartment();

const SEARCH_LABELS = {
  next: "Next",
  previous: "Previous",
  all: "Select all",
  "match case": "Match case",
  regexp: "Pattern",
  "by word": "Whole word",
  replace: "Replace",
  "replace all": "Replace all",
};

// The same tokens as the code in the chat, so themes change both.
const colors = HighlightStyle.define([
  { tag: [t.keyword, t.modifier, t.operatorKeyword, t.tagName], color: "var(--code-token-keyword)" },
  { tag: [t.string, t.special(t.string), t.regexp, t.escape, t.monospace], color: "var(--code-token-string)" },
  { tag: [t.number, t.bool, t.null, t.atom, t.self, t.constant(t.name)], color: "var(--code-token-constant)" },
  { tag: [t.comment, t.meta, t.processingInstruction], color: "var(--code-token-comment)" },
  {
    tag: [t.function(t.variableName), t.function(t.propertyName), t.definition(t.function(t.variableName)), t.macroName],
    color: "var(--code-token-function)",
  },
  { tag: [t.typeName, t.className, t.namespace, t.attributeName, t.labelName], color: "var(--code-token-link)" },
  { tag: [t.punctuation, t.operator], color: "var(--code-token-punctuation)" },
  { tag: [t.link, t.url], color: "var(--code-token-link)", textDecoration: "underline" },
  { tag: t.heading, color: "var(--code-token-keyword)", fontWeight: "650" },
  { tag: t.strong, fontWeight: "650" },
  { tag: t.emphasis, fontStyle: "italic" },
  { tag: t.inserted, color: "var(--code-token-inserted)" },
  { tag: t.deleted, color: "var(--code-token-deleted)" },
  { tag: t.invalid, color: "var(--text-danger)" },
]);

const look = EditorView.theme(
  {
    "&": { height: "100%", color: "var(--text-primary)", fontSize: "var(--editor-font-size)" },
    "&.cm-focused": { outline: "none" },
    ".cm-scroller": { fontFamily: "var(--font-mono)", lineHeight: "1.6" },
    ".cm-content": { padding: "var(--space-2) 0", caretColor: "var(--accent)" },
    ".cm-line": { padding: "0 var(--space-4) 0 var(--space-1)" },
    ".cm-cursor": { borderLeft: "2px solid var(--accent)" },
    ".cm-gutters": { border: "0", background: "var(--bg-panel)", color: "var(--text-tertiary)" },
    ".cm-lineNumbers .cm-gutterElement": { minWidth: "44px", padding: "0 var(--space-1) 0 var(--space-2)" },
    ".cm-activeLine": { background: "transparent" },
    "&.cm-focused .cm-activeLine": { background: "var(--bg-hover)" },
    ".cm-activeLineGutter": { background: "transparent", color: "var(--text-primary)" },
    ".cm-foldGutter .cm-gutterElement": { width: "14px", opacity: "0", transition: "opacity var(--duration-fast)" },
    ".cm-gutters:hover .cm-foldGutter .cm-gutterElement": { opacity: "1" },
    ".cm-foldPlaceholder": {
      padding: "0 var(--space-1)",
      border: "0",
      background: "var(--bg-selected)",
      color: "var(--text-secondary)",
    },
    "& > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, &.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground":
      { background: "var(--terminal-selection)" },
    ".cm-selectionMatch": { background: "var(--bg-selected)" },
    "&.cm-focused .cm-matchingBracket, .cm-matchingBracket": {
      background: "var(--bg-selected)",
      outline: "1px solid var(--border-strong)",
    },
    ".cm-nonmatchingBracket": { color: "var(--text-danger)" },
    ".cm-searchMatch": { background: "var(--bg-selected)", outline: "1px solid var(--border-strong)" },
    ".cm-searchMatch-selected": { background: "var(--accent)", color: "var(--text-on-accent)" },
    ".cm-searchMatch-selected *": { color: "inherit" },

    ".cm-panels": { background: "var(--bg-panel)", color: "var(--text-primary)" },
    ".cm-panels-top": { borderBottom: "1px solid var(--border-default)" },
    ".cm-panel.cm-search": {
      display: "flex",
      flexWrap: "wrap",
      alignItems: "center",
      gap: "var(--space-1)",
      padding: "var(--space-2) 40px var(--space-2) var(--space-2)",
      font: "var(--text-small) var(--font-ui)",
    },
    ".cm-panel.cm-search br": { flexBasis: "100%", height: "0", content: "''" },
    ".cm-panel.cm-search label": {
      display: "flex",
      alignItems: "center",
      gap: "var(--space-1)",
      margin: "0 var(--space-1)",
      color: "var(--text-secondary)",
      fontSize: "12px",
    },
    ".cm-panel.cm-search input[type=checkbox]": { margin: "0", accentColor: "var(--accent)" },
    ".cm-textfield": {
      width: "220px",
      height: "28px",
      margin: "0",
      padding: "0 var(--space-2)",
      border: "1px solid var(--border-default)",
      borderRadius: "var(--radius-small)",
      background: "var(--bg-raised)",
      color: "var(--text-primary)",
      fontSize: "var(--text-small)",
    },
    ".cm-textfield:focus": { outline: "none", borderColor: "var(--border-strong)" },
    ".cm-button": {
      height: "28px",
      margin: "0",
      padding: "0 var(--space-2)",
      border: "0",
      borderRadius: "var(--radius-small)",
      background: "none",
      color: "var(--text-secondary)",
      fontSize: "12px",
    },
    ".cm-button:hover": { background: "var(--bg-hover)", color: "var(--text-primary)" },
    ".cm-panel.cm-search [name=close]": {
      top: "var(--space-2)",
      right: "var(--space-2)",
      width: "28px",
      height: "28px",
      color: "var(--text-secondary)",
      fontSize: "18px",
    },
    ".cm-tooltip": {
      border: "1px solid var(--border-default)",
      borderRadius: "var(--radius-medium)",
      background: "var(--bg-raised)",
      boxShadow: "var(--shadow-overlay)",
      overflow: "hidden",
    },
    ".cm-tooltip.cm-tooltip-autocomplete > ul": { padding: "var(--space-1)", fontFamily: "var(--font-mono)" },
    ".cm-tooltip.cm-tooltip-autocomplete > ul > li": {
      padding: "3px var(--space-2)",
      borderRadius: "var(--radius-small)",
    },
    ".cm-tooltip.cm-tooltip-autocomplete > ul > li[aria-selected]": {
      background: "var(--bg-selected)",
      color: "var(--text-primary)",
    },
    ".cm-completionMatchedText": { color: "var(--accent)", textDecoration: "none" },
  },
  { dark: true },
);

/** The indentation the file already uses. Two spaces when it has none. */
function indentationOf(doc: Text): string {
  for (const line of doc.iterLines(1, Math.min(doc.lines, 500) + 1)) {
    const indent = /^(\t| {2,8})(?=[^\s*])/.exec(line)?.[1];
    if (indent) return indent;
  }
  return "  ";
}

export function createState(doc: Text, openTexts: () => Text[], onUpdate: (state: EditorState) => void): EditorState {
  const extensions: Extension = [
    lineNumbers(),
    foldGutter({ openText: "⌄", closedText: "›" }),
    codeFolding(),
    highlightActiveLineGutter(),
    highlightActiveLine(),
    highlightSpecialChars(),
    history(),
    drawSelection(),
    dropCursor(),
    EditorState.allowMultipleSelections.of(true),
    rectangularSelection(),
    crosshairCursor(),
    indentUnit.of(indentationOf(doc)),
    indentOnInput(),
    bracketMatching(),
    closeBrackets(),
    completion(openTexts),
    tooltips({
      tooltipSpace: ({ scrollDOM }) => {
        const { top, left, right, bottom } = scrollDOM.getBoundingClientRect();
        return { top, left, right, bottom: bottom - COVERED_BELOW };
      },
    }),
    highlightSelectionMatches(),
    search({ top: true }),
    EditorState.phrases.of(SEARCH_LABELS),
    scrollPastEnd(),
    EditorView.scrollMargins.of(() => ({ bottom: COVERED_BELOW })),
    syntaxHighlighting(colors),
    look,
    language.of([]),
    wrapping.of([]),
    // After Escape, Tab leaves the editor, so the keyboard is never trapped.
    keymap.of([
      ...closeBracketsKeymap,
      ...defaultKeymap,
      ...searchKeymap,
      ...historyKeymap,
      ...foldKeymap,
      ...completionKeymap,
      { key: "Tab", run: acceptCompletion },
      indentWithTab,
    ]),
    EditorView.contentAttributes.of({ "aria-label": "Code", spellcheck: "false" }),
    EditorView.updateListener.of((update) => onUpdate(update.state)),
  ];
  return EditorState.create({ doc, extensions });
}

export const wrapLines = (wraps: boolean) => wrapping.reconfigure(wraps ? EditorView.lineWrapping : []);

/** Loads the language that fits a file. Plain text when there is none. */
export async function loadLanguage(name: string, doc: Text) {
  const extension = await languageOf(name, doc);
  return extension && language.reconfigure(extension);
}
