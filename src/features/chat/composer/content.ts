import type { JSONContent } from "@tiptap/core";
import type { Mention, UserMessage } from "../conversation";

/** The attributes of a chip in the editor. `/` chips are commands. */
export interface ChipAttributes {
  id: string;
  label: string;
  kind: Mention["kind"] | "command";
  mentionSuggestionChar: "@" | "/" | "$";
  /** Only of a passage, which cannot be read again later. */
  quote?: Pick<Mention, "text" | "passage"> | null;
}

export const chipOf = ({ kind, id, label, text, passage }: Mention): ChipAttributes => ({
  id,
  label,
  kind,
  mentionSuggestionChar: kind === "skill" || kind === "projectSkill" ? "$" : "@",
  quote: kind === "passage" ? { text, passage } : null,
});

/** Puts the content of a message back in the editor. */
export function toDocument({ command, content }: Pick<UserMessage, "command" | "content">): JSONContent {
  const chip = (attrs: ChipAttributes): JSONContent => ({ type: "mention", attrs });
  const lines: JSONContent[][] = [[]];
  const add = (node: JSONContent) => lines[lines.length - 1].push(node);
  if (command) {
    add(chip({ id: command, label: command, kind: "command", mentionSuggestionChar: "/" }));
    add({ type: "text", text: " " });
  }
  for (const piece of content) {
    if (typeof piece !== "string") {
      add(chip(chipOf(piece)));
      continue;
    }
    piece.split("\n").forEach((text, i) => {
      if (i > 0) lines.push([]);
      if (text) add({ type: "text", text });
    });
  }
  return { type: "doc", content: lines.map((line) => ({ type: "paragraph", content: line })) };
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
        const { id, label, kind, quote } = node.attrs as ChipAttributes;
        if (kind === "command") command = id;
        else content.push({ kind, id, label, ...quote });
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
