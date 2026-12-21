import type { HighlighterCore, ThemedToken } from "shiki";

/** Loaded with the first code block. Each language is loaded when it is used. */
let loading: Promise<HighlighterCore> | null = null;

const THEME = "kraken";

async function createHighlighter(): Promise<HighlighterCore> {
  const [{ createHighlighterCore }, { createJavaScriptRegexEngine }, { createCssVariablesTheme }] =
    await Promise.all([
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

/** Colored lines of code, or null for a language that is not known. */
export async function highlight(code: string, language: string): Promise<ThemedToken[][] | null> {
  const { bundledLanguages } = await import("shiki/langs");
  const load = Object.entries(bundledLanguages).find(([name]) => name === language)?.[1];
  if (!load) return null;
  loading ??= createHighlighter();
  const highlighter = await loading;
  await highlighter.loadLanguage(load);
  return highlighter.codeToTokensBase(code, { lang: language, theme: THEME });
}
