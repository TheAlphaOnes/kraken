import type { MarkdownIt, StateBlock, StateInline } from "markdown-it";

/** What comes before the opening sign of a formula, and what cannot come after the closing one. */
const WORD = /[\p{L}\p{N}]/u;

/**
 * `$a$`, `$$a$$` and `\(a\)` in a line. Prices and shell variables stay text: a formula touches both of its
 * signs, and no letter or number stands directly outside of them.
 */
function inlineMath(state: StateInline, silent: boolean): boolean {
  const { src, pos, posMax } = state;
  const open = ["$$", "$", "\\(", "\\["].find((sign) => src.startsWith(sign, pos));
  if (!open) return false;
  const close = open === "\\(" ? "\\)" : open === "\\[" ? "\\]" : open;
  const start = pos + open.length;
  let end = src.indexOf(close, start);
  // `\$` is a dollar sign in the formula.
  while (end > 0 && open[0] === "$" && src[end - 1] === "\\") end = src.indexOf(close, end + close.length);
  if (end <= start || end + close.length > posMax) return false;
  const tex = src.slice(start, end);
  if (!tex.trim()) return false;
  if (open === "$" && (/^\s|\s$/.test(tex) || WORD.test(src[pos - 1] ?? "") || WORD.test(src[end + 1] ?? "")))
    return false;
  if (!silent) {
    const token = state.push("math", "", 0);
    token.content = tex;
    token.meta = { isDisplay: open === "$$" || open === "\\[" };
  }
  state.pos = end + close.length;
  return true;
}

/** `$$` or `\[` at the start of a line, up to the line that closes it. */
function blockMath(state: StateBlock, startLine: number, endLine: number, silent: boolean): boolean {
  if (state.sCount[startLine] - state.blkIndent >= 4) return false;
  const lineAt = (line: number) => state.src.slice(state.bMarks[line] + state.tShift[line], state.eMarks[line]).trim();
  const first = lineAt(startLine);
  const open = first.startsWith("$$") ? "$$" : first.startsWith("\\[") ? "\\[" : null;
  if (!open) return false;
  const close = open === "$$" ? "$$" : "\\]";

  const lines = [first.slice(open.length)];
  let line = startLine;
  while (!lines[lines.length - 1].endsWith(close)) {
    line++;
    // Without an end it is not a formula, or not yet.
    if (line >= endLine || (state.sCount[line] < state.blkIndent && lineAt(line))) return false;
    lines.push(lineAt(line));
  }
  const tex = lines.join("\n").slice(0, -close.length).trim();
  // `$$a$$ and $$b$$` is a line of text.
  if (!tex || tex.includes(close)) return false;
  if (silent) return true;
  const token = state.push("math", "", 0);
  token.block = true;
  token.content = tex;
  token.map = [startLine, line + 1];
  token.meta = { isDisplay: true };
  state.line = line + 1;
  return true;
}

export function mathRules(parser: MarkdownIt): void {
  // Before the rule that reads `\(` as a bracket.
  parser.inline.ruler.before("escape", "math", inlineMath);
  parser.block.ruler.before("fence", "math", blockMath, { alt: ["paragraph", "blockquote", "list"] });
}
