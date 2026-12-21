import { autocompletion, type Completion, type CompletionContext, type CompletionResult } from "@codemirror/autocomplete";
import { language, syntaxTree } from "@codemirror/language";
import { EditorState, type Extension, type Text } from "@codemirror/state";

const WORD = /[\p{L}_$][\p{L}\p{N}_$]*/gu;
const WORD_BEFORE = /[\p{L}_$][\p{L}\p{N}_$]*$/u;
const WORD_AFTER = /^[\p{L}\p{N}_$]*/u;
const SHORTEST = 3;
const MOST_CHARACTERS = 500_000;

/** Texts never change in place, so the words of one are read once. */
const wordsOfText = new WeakMap<Text, Set<string>>();

function wordsOf(text: Text): Set<string> {
  let words = wordsOfText.get(text);
  if (!words) {
    const found = text.sliceString(0, MOST_CHARACTERS).match(WORD) ?? [];
    words = new Set(found.filter((word) => word.length >= SHORTEST));
    wordsOfText.set(text, words);
  }
  return words;
}

/** The fixed words of a language, which its grammar names. */
function keywordsOf(state: EditorState): string[] {
  const parser = state.facet(language)?.parser;
  if (!parser || !("nodeSet" in parser)) return [];
  const { types } = parser.nodeSet as { types: readonly { name: string }[] };
  return types.map(({ name }) => name).filter((name) => /^[a-z]{2,}$/.test(name));
}

/** Names from the open files, and keywords when the language adds none itself. */
function completeWords(openTexts: () => Text[]) {
  return (context: CompletionContext): CompletionResult | null => {
    const { state, pos, explicit } = context;
    const before = context.matchBefore(WORD_BEFORE);
    if (!before && !explicit) return null;
    const isProse = !state.facet(language) || state.facet(language)?.name === "markdown";
    const isComment = /comment/i.test(syntaxTree(state).resolveInner(pos, -1).name);
    if ((isProse || isComment) && !explicit) return null;

    const line = state.doc.lineAt(pos);
    const after = WORD_AFTER.exec(line.text.slice(pos - line.from))?.[0] ?? "";
    const unfinished = (before?.text ?? "") + after;
    const options = new Map<string, Completion>();
    // This source is one of them.
    if (state.languageDataAt("autocomplete", pos).length < 2) {
      for (const label of keywordsOf(state)) options.set(label, { label, type: "keyword" });
    }
    for (const text of new Set([state.doc, ...openTexts()])) {
      for (const label of wordsOf(text)) {
        // Without a type, the list drops it when the language offers the same name.
        if (label !== unfinished && !options.has(label)) options.set(label, { label });
      }
    }
    return { from: before?.from ?? pos, options: [...options.values()], validFor: /^[\p{L}\p{N}_$]*$/u };
  };
}

export function completion(openTexts: () => Text[]): Extension {
  const data = [{ autocomplete: completeWords(openTexts) }];
  return [autocompletion({ icons: false }), EditorState.languageData.of(() => data)];
}
