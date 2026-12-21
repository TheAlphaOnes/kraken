import type { JSONContent } from "@tiptap/core";
import type { Mention } from "../conversation";

/** The attributes of a chip in the editor. `/` chips are commands. */
export interface ChipAttributes {
  id: string;
  label: string;
  kind: Mention["kind"] | "command";
  mentionSuggestionChar: "@" | "/" | "$";
}

/** Turns the editor's document into the content of a message. */
export function readContent(document: JSONContent): {
  command?: string;
  content: (string | Mention)[];
} {
  let command: string | undefined;
  const content: (string | Mention)[] = [];

  function addText(text: string) {
    const last = content.length - 1;
    if (typeof content[last] === "string") content[last] += text;
    else content.push(text);
  }

  document.content?.forEach((paragraph, i) => {
    if (i > 0) addText("\n");
    for (const node of paragraph.content ?? []) {
      if (node.type === "hardBreak") addText("\n");
      else if (node.type === "text") addText(node.text ?? "");
      else if (node.type === "mention") {
        const { id, label, kind } = node.attrs as ChipAttributes;
        if (kind === "command") command = id;
        else content.push({ kind, id, label });
      }
    }
  });
  return { command, content: trim(content) };
}

function trim(content: (string | Mention)[]): (string | Mention)[] {
  return content
    .map((piece, i) => {
      if (typeof piece !== "string") return piece;
      const start = i === 0 ? piece.replace(/^\s+/, "") : piece;
      return i === content.length - 1 ? start.replace(/\s+$/, "") : start;
    })
    .filter((piece) => piece !== "");
}
