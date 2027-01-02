import { generateJSON, type Editor, type JSONContent } from "@tiptap/core";
import Image from "@tiptap/extension-image";
import { TaskItem, TaskList } from "@tiptap/extension-list";
import { TableKit } from "@tiptap/extension-table";
import StarterKit from "@tiptap/starter-kit";
import MarkdownIt from "markdown-it";
import { readValue } from "../../lib/local-store";
import { krakenOf } from "../project/kraken-api";

/** The notes of a project, for the scratchpad and for the agents. */

const NOTES = "scratchpad";

/** Its width is a part of the width of the notes, in percent, so that it also fits a narrow sidebar. */
const Picture = Image.extend({
  addAttributes() {
    return {
      ...this.parent?.(),
      width: {
        default: null,
        parseHTML: (element) => Number(element.dataset.width) || null,
        renderHTML: ({ width }) => (width ? { "data-width": width, style: `width: ${width}%` } : {}),
      },
    };
  },
});

/** What notes can hold. */
export const NOTE_EXTENSIONS = [
  StarterKit.configure({ link: { openOnClick: false } }),
  TaskList,
  TaskItem.configure({ nested: true }),
  TableKit,
  Picture.configure({ allowBase64: true }),
];

/** The scratchpads that are open, by project. Each has newer notes than its file. */
const open = new Map<string, Editor>();
export function register(project: string, editor: Editor): () => void {
  open.set(project, editor);
  return () => void (open.get(project) === editor && open.delete(project));
}

/** What is still written, so that nobody reads the notes from before. */
let saving: Promise<unknown> = Promise.resolve();

/** One after the other, so that none writes over what another one added. */
function inTurn(work: () => Promise<void>): Promise<void> {
  const done = saving.then(work);
  saving = done.catch(() => {}); // Whoever saves hears of it.
  return done;
}

const writeFile = async (project: string, text: string) => void (await krakenOf(project, "notes").write(NOTES, text));

export function saveNotes(project: string, content: JSONContent): Promise<void> {
  const text = JSON.stringify(content);
  return inTurn(() => writeFile(project, text));
}

export async function loadNotes(project: string): Promise<JSONContent | undefined> {
  for (;;) {
    const before = saving;
    await before;
    const content = await readFile(project);
    // Something was added meanwhile, such as the last words of a dictation.
    if (before === saving) return content;
  }
}

async function readFile(project: string): Promise<JSONContent | undefined> {
  const notes = krakenOf(project, "notes");
  const isSaved = (await notes.list()).some(({ name }) => name === NOTES);
  // Before the `.kraken` folder, the notes were in the browser storage.
  return isSaved ? JSON.parse((await notes.read(NOTES)).text) : readValue<JSONContent>(`scratchpad:${project}`);
}

/** The notes as Markdown. */
export async function readNotes(project: string): Promise<string> {
  const content = open.get(project)?.getJSON() ?? (await loadNotes(project));
  return content ? blocks(content).trim() : "";
}

/** Adds Markdown at the end. What the user wrote stays as it is. */
export const addNotes = (project: string, markdown: string) => append(project, toNotes(markdown));

/** Adds what the user said at the end, as plain text. */
export const addWords = (project: string, text: string) =>
  append(project, [{ type: "paragraph", content: [{ type: "text", text }] }]);

const contentOf = async (project: string) =>
  (open.get(project)?.getJSON() ?? (await loadNotes(project)))?.content ?? [];

export const hasNotes = async (project: string) =>
  (await contentOf(project)).some(({ type, content }) => type !== "paragraph" || content);

/** Adds the notes of one project at the end of those of another, which has them too then. */
export const copyNotes = async (from: string, to: string) => append(to, await contentOf(from));

async function append(project: string, added: JSONContent[]): Promise<void> {
  const editor = open.get(project);
  if (editor) {
    if (editor.isEmpty) editor.commands.setContent(added, { emitUpdate: true });
    // The cursor of the user stays, and with it the place of what they say.
    else editor.commands.insertContentAt(editor.state.doc.content.size, added, { updateSelection: false });
    return;
  }
  await inTurn(async () => {
    const before = ((await readFile(project))?.content ?? []).slice();
    // The empty line that the editor keeps at the end.
    while (before.length > 0 && before[before.length - 1].type === "paragraph" && !before[before.length - 1].content)
      before.pop();
    await writeFile(project, JSON.stringify({ type: "doc", content: [...before, ...added] }));
  });
}

// A picture from the web would tell its server that the notes are open.
const parser = new MarkdownIt({ html: false, linkify: true }).disable("image");

const TASK = /^\s*\[([ xX])\]\s+/;

function toNotes(markdown: string): JSONContent[] {
  // Nothing in this document runs or loads.
  const page = new DOMParser().parseFromString(parser.render(markdown), "text/html");
  for (const list of page.querySelectorAll("ul")) {
    // Markdown makes one list of to-dos and points that follow each other. The notes have a list for each.
    let part: HTMLElement | undefined;
    for (const item of [...list.children] as HTMLElement[]) {
      const [, mark] = TASK.exec(item.textContent ?? "") ?? [];
      const type = mark ? "taskList" : "list";
      if (part?.dataset.type !== type) {
        part = page.createElement("ul");
        part.dataset.type = type;
        list.before(part);
      }
      part.append(item);
      if (!mark) continue;
      item.dataset.type = "taskItem";
      item.dataset.checked = String(mark !== " ");
      const texts = page.createTreeWalker(item, NodeFilter.SHOW_TEXT);
      while (texts.nextNode() && !texts.currentNode.nodeValue?.trim());
      texts.currentNode.nodeValue = texts.currentNode.nodeValue?.replace(TASK, "") ?? "";
    }
    list.remove();
  }
  return generateJSON(page.body.innerHTML, NOTE_EXTENSIONS).content ?? [];
}

const blocks = (node: JSONContent) => (node.content ?? []).map(toMarkdown).join("\n\n");
const indent = (text: string, by: string) => text.replace(/\n(?=.)/g, `\n${by}`);

function toMarkdown(node: JSONContent): string {
  const words = () => (node.content ?? []).map(inline).join("");
  const list = (sign: (item: JSONContent, index: number) => string) =>
    (node.content ?? [])
      .map((item, i) => {
        const text = (item.content ?? []).map(toMarkdown).join("\n");
        return `${sign(item, i)} ${indent(text, "   ")}`;
      })
      .join("\n");
  switch (node.type) {
    case "heading":
      return `${"#".repeat(node.attrs?.level ?? 1)} ${words()}`;
    case "bulletList":
      return list(() => "-");
    case "orderedList":
      return list((_, i) => `${(node.attrs?.start ?? 1) + i}.`);
    case "taskList":
      return list(({ attrs }) => `- [${attrs?.checked ? "x" : " "}]`);
    case "codeBlock":
      return `\`\`\`${node.attrs?.language ?? ""}\n${words()}\n\`\`\``;
    case "blockquote":
      return blocks(node).replace(/^/gm, "> ");
    case "horizontalRule":
      return "---";
    case "image":
      return node.attrs?.alt ? `(a picture: ${node.attrs.alt})` : "(a picture)";
    case "table": {
      const rows = (node.content ?? []).map((row) => {
        const cells = (row.content ?? []).map((cell) => blocks(cell).replace(/\n+/g, " ").replace(/\|/g, "\\|"));
        return { line: `| ${cells.join(" | ")} |`, count: cells.length };
      });
      const [first, ...others] = rows;
      if (!first) return "";
      return [first.line, `|${" --- |".repeat(first.count)}`, ...others.map(({ line }) => line)].join("\n");
    }
    default:
      return words();
  }
}

function inline({ type, text = "", marks = [] }: JSONContent): string {
  if (type === "hardBreak") return "\n";
  return marks.reduce((text, { type, attrs }) => {
    if (type === "bold") return `**${text}**`;
    if (type === "italic") return `*${text}*`;
    if (type === "strike") return `~~${text}~~`;
    if (type === "code") return `\`${text}\``;
    return type === "link" ? `[${text}](${attrs?.href})` : text;
  }, text);
}
