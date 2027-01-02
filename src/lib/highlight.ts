import type { GrammarState, HighlighterCore, ThemedToken } from "shiki";

/** Loaded with the first code block. Each language is loaded when it is used. */
let loading: Promise<HighlighterCore> | null = null;

const THEME = "kraken";

async function createHighlighter(): Promise<HighlighterCore> {
  const [{ createHighlighterCore }, { createJavaScriptRegexEngine }, { createCssVariablesTheme }] = await Promise.all([
    import("shiki/core"),
    import("shiki/engine/javascript"),
    import("shiki/core"),
  ]);
  return createHighlighterCore({
    // The colors are design tokens, see `--code-*` in tokens.css.
    themes: [createCssVariablesTheme({ name: THEME, variablePrefix: "--code-" })],
    engine: createJavaScriptRegexEngine({ forgiving: true }),
  });
}

/** The code that was colored last, the oldest first. */
const kept = new Map<string, ThemedToken[][]>();
const KEPT_BLOCKS = 200;
/** Longer code would need too much memory. */
const KEPT_LENGTH = 20_000;
const keyOf = (code: string, language: string) => `${language}\n${code}`;

/** The colored lines, when this code was colored before. */
export const highlighted = (code: string, language: string) => kept.get(keyOf(code, language));

/** Null for a language that is not known. */
async function readyFor(language: string): Promise<HighlighterCore | null> {
  const { bundledLanguages } = await import("shiki/langs");
  const load = Object.entries(bundledLanguages).find(([name]) => name === language)?.[1];
  if (!load) return null;
  loading ??= createHighlighter();
  const highlighter = await loading;
  await highlighter.loadLanguage(load);
  return highlighter;
}

/** Colored lines of code, or null for a language that is not known. `keep` is for code that will not change. */
export async function highlight(code: string, language: string, keep = false): Promise<ThemedToken[][] | null> {
  const highlighter = await readyFor(language);
  if (!highlighter) return null;
  const lines = highlighter.codeToTokensBase(code, { lang: language, theme: THEME });
  if (keep && code.length <= KEPT_LENGTH) {
    kept.set(keyOf(code, language), lines);
    if (kept.size > KEPT_BLOCKS) kept.delete(kept.keys().next().value!);
  }
  return lines;
}

/** For code that grows at its end. Lines that are whole are colored once, and stay the same objects. */
export function createGrowingHighlight(): typeof highlight {
  let language = "";
  let doneCode = "";
  let doneLines: ThemedToken[][] = [];
  let state: GrammarState | undefined;

  return async (code, nextLanguage) => {
    const highlighter = await readyFor(nextLanguage);
    if (!highlighter) return null;
    if (language !== nextLanguage || !code.startsWith(doneCode)) {
      [language, doneCode, doneLines, state] = [nextLanguage, "", [], undefined];
    }
    const color = (text: string) =>
      highlighter.codeToTokensBase(text, { lang: nextLanguage, theme: THEME, grammarState: state });
    const end = code.lastIndexOf("\n") + 1;
    if (end > doneCode.length) {
      const lines = color(code.slice(doneCode.length, end - 1));
      doneLines = [...doneLines, ...lines];
      state = highlighter.getLastGrammarState(lines);
      doneCode = code.slice(0, end);
    }
    return [...doneLines, ...color(code.slice(doneCode.length))];
  };
}
