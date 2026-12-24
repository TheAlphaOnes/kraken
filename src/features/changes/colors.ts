import type { ThemedToken } from "shiki";
import { highlight } from "../../lib/highlight";
import type { Line } from "./patch";

/** The colored pieces of each line. Null for a language that is not known. */
export async function colorsOf(path: string, lines: readonly Line[]): Promise<Map<Line, ThemedToken[]> | null> {
  // Shiki names most of its languages after the ending of their files.
  const language = path.slice(path.lastIndexOf(".") + 1).toLowerCase();
  const colors = new Map<Line, ThemedToken[]>();
  // The old and the new text on their own, because a mix of both is no valid code.
  for (const other of ["added", "removed"]) {
    const side = lines.filter(({ kind }) => kind !== other);
    const tokens = await highlight(side.map(({ text }) => text).join("\n"), language);
    if (!tokens) return null;
    side.forEach((line, i) => colors.set(line, tokens[i] ?? []));
  }
  return colors;
}
