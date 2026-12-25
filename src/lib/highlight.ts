import type { HighlighterCore, ThemedToken } from "shiki";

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

/** Colored lines of code, or null for a language that is not known. `keep` is for code that will not change. */
export async function highlight(code: string, language: string, keep = false): Promise<ThemedToken[][] | null> {
  const { bundledLanguages } = await import("shiki/langs");
  const load = Object.entries(bundledLanguages).find(([name]) => name === language)?.[1];
  if (!load) return null;
  loading ??= createHighlighter();
  const highlighter = await loading;
  await highlighter.loadLanguage(load);
  const lines = highlighter.codeToTokensBase(code, { lang: language, theme: THEME });
  if (keep && code.length <= KEPT_LENGTH) {
    kept.set(keyOf(code, language), lines);
    if (kept.size > KEPT_BLOCKS) kept.delete(kept.keys().next().value!);
  }
  return lines;
}
