import type { InjectionKey } from "vue";
import type { Mention, Message } from "./conversation";

/** Shows the place in the chat that a passage was taken from. */
export const GO_TO_PASSAGE: InjectionKey<(passage: Mention) => void> = Symbol("go to passage");

/** More is a whole reply, which the agent knows already. */
const LONGEST = 8000;
/** The words of the chip. */
const LABEL_LENGTH = 32;
/** The words around it tell which of two equal ones it is, to the agent and to the search for its place. */
const AROUND = 60;

interface Piece {
  node: Text;
  start: number;
  end: number;
}

const BLOCK = "p, li, th, td, pre, h1, h2, h3, h4, h5, h6, blockquote, summary";

/** The text that can be selected, and where each piece of it stands. */
function lettersIn(range: Range): { text: string; pieces: Piece[] } {
  const root = range.commonAncestorContainer;
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  const pieces: Piece[] = [];
  let text = "";
  let block: Element | null = null;
  for (
    let node: Node | null = root.nodeType === Node.TEXT_NODE ? root : walker.nextNode();
    node;
    node = walker.nextNode()
  ) {
    if (!range.intersectsNode(node)) continue;
    const element = node.parentElement!;
    const style = getComputedStyle(element);
    if ((style.userSelect || style.webkitUserSelect) === "none" || element.closest("button")) continue;
    const own = node as Text;
    const start = own === range.startContainer ? range.startOffset : 0;
    const end = own === range.endContainer ? range.endOffset : own.length;
    if (start < end) pieces.push({ node: own, start, end });
    const next = element.closest(BLOCK);
    if (text && next !== block) text += "\n";
    block = next;
    text += own.data.slice(start, end);
  }
  return { text, pieces };
}

/** Spaces are others on the screen than in the page. */
const compact = (text: string) => text.replace(/\s+/g, "");
const oneLine = (text: string) => text.replace(/\s+/g, " ");

/** What the user selected in one message. Null for nothing, and for what goes over more than one. */
export function selectedIn(list: HTMLElement): { message: Element; range: Range } | null {
  const selection = window.getSelection();
  if (!selection || selection.isCollapsed || selection.rangeCount !== 1) return null;
  const selected = selection.getRangeAt(0);
  const message = [...list.children].find((child) => child.contains(selected.startContainer));
  if (!message) return null;
  // Three clicks also take the start of what comes next.
  const range = selected.cloneRange();
  if (!message.contains(range.endContainer)) range.setEndAfter(message.lastChild!);
  const text = lettersIn(range).text.trim();
  if (!text || text !== lettersIn(selected).text.trim()) return null;
  return { message, range };
}

export function toPassage({ id, role }: Message, element: Element, range: Range): Mention {
  const whole = document.createRange();
  whole.selectNodeContents(element);
  const before = whole.cloneRange();
  before.setEnd(range.startContainer, range.startOffset);
  const after = whole.cloneRange();
  after.setStart(range.endContainer, range.endOffset);
  // The selection itself knows the lines. `range` can be one that ends earlier.
  const text = (window.getSelection()?.toString() ?? range.toString()).trim().slice(0, LONGEST);
  const line = oneLine(text);
  return {
    kind: "passage",
    id,
    label: line.length > LABEL_LENGTH ? `${line.slice(0, LABEL_LENGTH).trimEnd()}…` : line,
    text,
    passage: {
      from: role,
      before: oneLine(lettersIn(before).text).slice(-AROUND),
      after: oneLine(lettersIn(after).text).slice(0, AROUND),
    },
  };
}

const MARK = "chat-passage";
/** Long enough to find it with the eyes. */
const MARK_TIME = 1800;
let marking: number | undefined;

/** Shows for a moment which words were meant. The page marks them itself, so the message does not change. */
export function markPassage(range: Range): void {
  window.clearTimeout(marking);
  CSS.highlights?.set(MARK, new Highlight(range));
  marking = window.setTimeout(() => CSS.highlights?.delete(MARK), MARK_TIME);
}

/** Where a passage stands in its message now. Null when it is folded, or no longer there. */
export function findPassage(element: Element, { text = "", passage }: Mention): Range | null {
  const whole = document.createRange();
  whole.selectNodeContents(element);
  const { pieces } = lettersIn(whole);
  const letters = pieces.flatMap(({ node }) => [...node.data.matchAll(/\S/g)].map(({ index }) => ({ node, index })));
  const all = letters.map(({ node, index }) => node.data[index]).join("");
  const wanted = compact(text);
  if (!wanted) return null;
  const before = compact(passage?.before ?? "");
  const exact = all.indexOf(before + wanted + compact(passage?.after ?? ""));
  const at = exact < 0 ? all.indexOf(wanted) : exact + before.length;
  if (at < 0) return null;
  const range = document.createRange();
  const [first, last] = [letters[at], letters[at + wanted.length - 1]];
  range.setStart(first.node, first.index);
  range.setEnd(last.node, last.index + 1);
  return range;
}
