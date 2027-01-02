import type { GrammarState, HighlighterCore, ThemedToken } from "shiki";

/**
 * Colors code away from the page. The first code in TypeScript builds all of its patterns, which takes half a second
 * in WebKit, and in the page nothing else could happen meanwhile.
 */

export interface ColorRequest {
  id: number;
  code: string;
  language: string;
  /** Names code that grows at its end. Lines of it that are whole are colored once. */
  growing?: number;
}

export type ColorReply = { id: number } & (
  | { type: "colored"; /** The lines before this one stay. */ from: number; lines: ThemedToken[][] }
  | { type: "unknown" }
  | { type: "failed"; reason: string }
);

/** Loaded with the first code. Each language is loaded when it is used. */
let loading: Promise<HighlighterCore> | null = null;

const THEME = "kraken";

async function createHighlighter(): Promise<HighlighterCore> {
  const [{ createHighlighterCore, createCssVariablesTheme }, { createJavaScriptRegexEngine }] = await Promise.all([
    import("shiki/core"),
    import("shiki/engine/javascript"),
  ]);
  return createHighlighterCore({
    // The colors are design tokens, see `--code-*` in tokens.css.
    themes: [createCssVariablesTheme({ name: THEME, variablePrefix: "--code-" })],
    engine: createJavaScriptRegexEngine({ forgiving: true }),
  });
}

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

interface Grown {
  language: string;
  code: string;
  count: number;
  state?: GrammarState;
}
/** What of each growing code is whole, the one used last at the end. */
const grown = new Map<number, Grown>();
/** More than an agent writes at a time. One that is let go is only colored from its start again. */
const KEPT_GROWN = 20;

function colorGrown(highlighter: HighlighterCore, key: number, code: string, language: string) {
  let known = grown.get(key);
  if (known?.language !== language || !code.startsWith(known.code)) known = { language, code: "", count: 0 };
  grown.delete(key);
  grown.set(key, known);
  if (grown.size > KEPT_GROWN) grown.delete(grown.keys().next().value!);

  const color = (text: string) =>
    highlighter.codeToTokensBase(text, { lang: language, theme: THEME, grammarState: known.state });
  const from = known.count;
  const lines: ThemedToken[][] = [];
  const end = code.lastIndexOf("\n") + 1;
  if (end > known.code.length) {
    const whole = color(code.slice(known.code.length, end - 1));
    lines.push(...whole);
    known.state = highlighter.getLastGrammarState(whole);
    known.code = code.slice(0, end);
    known.count += whole.length;
  }
  lines.push(...color(code.slice(known.code.length)));
  return { from, lines };
}

async function answer({ id, code, language, growing }: ColorRequest): Promise<ColorReply> {
  try {
    const highlighter = await readyFor(language);
    if (!highlighter) return { id, type: "unknown" };
    if (growing !== undefined) return { id, type: "colored", ...colorGrown(highlighter, growing, code, language) };
    return {
      id,
      type: "colored",
      from: 0,
      lines: highlighter.codeToTokensBase(code, { lang: language, theme: THEME }),
    };
  } catch (error) {
    return { id, type: "failed", reason: String(error) };
  }
}

self.onmessage = async ({ data }: MessageEvent<ColorRequest>) => self.postMessage(await answer(data));
