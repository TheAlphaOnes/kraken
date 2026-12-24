/** Reads the changes of one file as Git writes them. */

export interface Line {
  kind: "same" | "added" | "removed";
  /** Its number in the new file, or in the old one when it was removed. */
  number: number;
  text: string;
  /** The place of its hunk in the patch, from 0. */
  hunk: number;
}

export function readPatch(patch: string): Line[] {
  const lines: Line[] = [];
  let before = 0;
  let after = 0;
  let part = -1;
  for (const row of patch.split("\n")) {
    const hunk = /^@@ -(\d+)(?:,\d+)? \+(\d+)/.exec(row);
    if (hunk) {
      before = Number(hunk[1]);
      after = Number(hunk[2]);
      part++;
      continue;
    }
    // The names of the file come before the first part.
    if (after === 0 && before === 0) continue;
    const kind = row[0] === "+" ? "added" : row[0] === "-" ? "removed" : row[0] === " " ? "same" : null;
    if (!kind) continue;
    lines.push({ kind, number: kind === "removed" ? before : after, text: row.slice(1), hunk: part });
    if (kind !== "added") before++;
    if (kind !== "removed") after++;
  }
  return lines;
}

/** Each hunk without its line numbers, which other changes in the file move. */
export function hunksOf(patch: string): string[] {
  return patch
    .split(/^@@ -.*$/m)
    .slice(1)
    .map((text) => text.trim());
}
