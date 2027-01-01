import { h, type VNodeChild } from "vue";
import MarkdownIt, { type Env, type MarkdownIt as Parser, type Token } from "markdown-it";
import remend from "remend";
import AlertNote from "./AlertNote.vue";
import ChartBlock from "./ChartBlock.vue";
import CodeBlock from "./CodeBlock.vue";
import DiagramBlock from "./DiagramBlock.vue";
import ExternalLink from "./ExternalLink.vue";
import { isFileName } from "./local-links";
import LocalPicture from "./LocalPicture.vue";
import { mathRules } from "./math-rules";
import MathText from "./MathText.vue";
import PendingBlock from "./PendingBlock.vue";
import SealedPage from "./SealedPage.vue";
import TableBlock from "./TableBlock.vue";

// Raw HTML stays text. Everything becomes Vue nodes, so no markup is injected.
const parser = new MarkdownIt({ html: false, linkify: true }).use(mathRules).use(lineBreaks);
/** For files, which often have raw HTML. */
const pageParser = new MarkdownIt({ html: true, linkify: true }).use(mathRules);

/** `<br>` is the only way to break a line in a table, so agents write it. */
function lineBreaks(markdown: Parser): void {
  markdown.inline.ruler.before("html_inline", "break", (state, silent) => {
    const tag = /^<br\s*\/?>/i.exec(state.src.slice(state.pos, state.pos + 8));
    if (!tag) return false;
    if (!silent) state.push("hardbreak", "br", 0);
    state.pos += tag[0].length;
    return true;
  });
}

export type AlertKind = "note" | "tip" | "important" | "warning" | "caution";
const ALERT = /^\[!(note|tip|important|warning|caution)\][ \t]*(?:\n|$)/i;

/** What a page can do that a message cannot. */
export interface PageActions {
  /** An address in the project, or `#` and a heading. */
  open: (address: string) => void;
  /** Checks or clears the task in this line, from 0. */
  check: (line: number) => void;
  /** Makes an address in the project one that an image can show. */
  picture: (address: string) => Promise<string>;
}

/** Settings in front of the text, as many tools write them. */
const FRONT_MATTER = /^---\r?\n([\s\S]*?)\r?\n---[ \t]*(?:\r?\n|$)/;

/** A whole file. In one piece, because links can be defined at its end. */
export function renderPage(source: string, page: PageActions): VNodeChild[] {
  const front = FRONT_MATTER.exec(source);
  // Empty lines in its place keep the numbers of the others.
  const text = front ? front[0].replace(/[^\n]+/g, "") + source.slice(front[0].length) : source;
  const tokens = pageParser.parse(text, {});
  const names = new Map<string, number>();
  tokens.forEach((token, i) => {
    const next = tokens[i + 1];
    if (token.type === "heading_open") token.attrSet("data-heading", headingName(next.content, names));
  });
  markTokens(tokens, text);
  const body = renderTokens(tokens, page);
  return front ? [h(CodeBlock, { code: front[1], language: "yaml" }), ...body] : body;
}

/** Notes on the tokens what Markdown itself does not know. */
function markTokens(tokens: Token[], source: string): void {
  markTasks(tokens);
  markAlerts(tokens);
  const lines = source.split("\n");
  for (const token of tokens) {
    if (token.type !== "fence" || !token.map) continue;
    const [start, end] = token.map;
    // Without its last line, an agent still writes it.
    const isClosed = end - start > 1 && (lines[end - 1] ?? "").replace(/^[\s>]+/, "").startsWith(token.markup);
    token.meta = { isClosed };
  }
}

/** Notes on each quote that starts with a line such as `[!NOTE]` which kind it is, and takes that line away. */
function markAlerts(tokens: Token[]): void {
  tokens.forEach((token, i) => {
    const quote = tokens[i - 2];
    const kind = token.type === "inline" && quote?.type === "blockquote_open" && ALERT.exec(token.content)?.[1];
    if (!kind || !token.children) return;
    quote.meta = { kind: kind.toLowerCase() };
    const end = token.children.findIndex(({ type }) => type === "softbreak" || type === "hardbreak");
    token.children = end < 0 ? [] : token.children.slice(end + 1);
    // Nothing else stands in this paragraph.
    if (end < 0) tokens[i - 1].hidden = true;
  });
}

/** Notes on each list item that starts with a box whether it is done. */
function markTasks(tokens: Token[]): void {
  tokens.forEach((token, i) => {
    // A list item, its paragraph and then its words.
    const item = tokens[i - 2];
    const box = token.type === "inline" && item?.type === "list_item_open" && /^\[([ xX])\]\s/.exec(token.content);
    const [first] = token.children ?? [];
    if (!box || first?.type !== "text") return;
    first.content = first.content.slice(box[0].length);
    item.meta = { isChecked: box[1] !== " ", line: item.map?.[0] ?? 0 };
  });
}

/** The names that GitHub gives to headings, so that links to them work. */
function headingName(text: string, taken: Map<string, number>): string {
  const name = text
    .toLowerCase()
    .replace(/[^\p{L}\p{N}\s_-]/gu, "")
    .trim()
    .replace(/\s/g, "-");
  const count = taken.get(name) ?? 0;
  taken.set(name, count + 1);
  return count ? `${name}-${count}` : name;
}

const HTML_TAGS = new Set(
  "p div span b strong i em u s del code pre kbd sub sup br hr h1 h2 h3 h4 h5 h6 ul ol li table thead tbody tr th td blockquote details summary".split(
    " ",
  ),
);
const HIDDEN_TAGS = new Set(["script", "style", "template", "iframe", "object", "noscript"]);

/** Raw HTML as nodes of our own. The parser runs no scripts and loads nothing, and only known tags are kept. */
function renderHtml(html: string, page: PageActions): VNodeChild[] {
  const convert = (node: Node): VNodeChild => {
    if (node.nodeType === Node.TEXT_NODE) return node.textContent;
    if (!(node instanceof Element)) return null;
    const tag = node.localName;
    if (HIDDEN_TAGS.has(tag)) return null;
    if (tag === "img") return renderPicture(node.getAttribute("src") ?? "", node.getAttribute("alt") ?? "", page);
    const children = [...node.childNodes].map(convert);
    if (tag === "a") return renderLink(node.getAttribute("href") ?? "", children, page);
    if (!HTML_TAGS.has(tag)) return children;
    const isCentered = node.getAttribute("align") === "center";
    return h(tag, isCentered ? { style: { textAlign: "center" } } : {}, children);
  };
  return [...new DOMParser().parseFromString(html, "text/html").body.childNodes].map(convert);
}

/** Not a web address, so it is one in the project. */
const isLocal = (address: string) => !/^[a-z][a-z\d+.-]*:|^\/\//i.test(address);

function renderLink(href: string, children: VNodeChild[], page?: PageActions): VNodeChild {
  if (!page || !isLocal(href)) {
    const [words] = children;
    const isBare = children.length === 1 && typeof words === "string" && /^(https?:\/\/|github\.com\/)/.test(words);
    return h(ExternalLink, { href, isBare }, () => children);
  }
  const onClick = (event: Event) => (event.preventDefault(), page.open(href));
  return h("a", { href, title: href, onClick }, children);
}

/** One of the web is not loaded by itself, because that would tell its server about the user. */
function renderPicture(
  source: string,
  name: string,
  page?: PageActions,
  picture?: (address: string) => Promise<string>,
): VNodeChild {
  const load = page?.picture ?? picture;
  if (load && isLocal(source)) return h(LocalPicture, { source, name, load });
  return h(ExternalLink, { href: source }, () => name || source);
}

/** Where the links go that are defined in a line of their own, such as `[docs]: https://…`. */
export type References = NonNullable<Env["references"]>;

export interface Blocks {
  sources: string[];
  /** The same object as long as nothing was added. */
  references: References;
}

/** The first line of each top block. Notes the links that are defined in the text. */
function startsOf(source: string, references: References): number[] {
  return parser
    .parse(source, { references })
    .flatMap((token) => (token.level === 0 && token.nesting >= 0 && token.map ? [token.map[0]] : []));
}

/**
 * Splits markdown into its top blocks. While a reply streams in, only the last block changes: the others do not
 * render again, and their text is not read again.
 */
export function createSplitter(): (source: string) => Blocks {
  let done: string[] = [];
  /** The text of the blocks in `done`. */
  let doneText = "";
  let doneReferences: References = {};
  let references: References = {};

  return (text) => {
    const source = text.replace(/\r\n?/g, "\n");
    if (!source.startsWith(doneText)) [done, doneText, doneReferences] = [[], "", {}];
    const rest = source.slice(doneText.length);
    const found = { ...doneReferences };
    const starts = startsOf(rest, found);
    const lines = rest.split("\n");
    const sources = starts.map((start, i) => lines.slice(start, starts[i + 1]).join("\n"));
    const all = [...done, ...sources];

    if (starts.length > 1) {
      const finished = lines.slice(0, starts[starts.length - 1]).join("\n") + "\n";
      // Without the last block, where a link can still be half written.
      startsOf(finished, doneReferences);
      done = [...done, ...sources.slice(0, -1)];
      doneText += finished;
    }
    if (JSON.stringify(found) !== JSON.stringify(references)) references = found;
    return { sources: all, references };
  };
}

/** The first row of a table, which is one only when the line below it is there. */
const TABLE_START = /^\|[^\n]*(?:\n[|:\s-]*)?$/;

/** The sign of code, or a part of a fence, with nothing after it yet. */
const OPEN_CODE = /(?<=^|[\s(])`{1,2}$/;

/** Ends what an agent has begun to write, so that no signs show up and go away again. */
function complete(source: string): string {
  if (TABLE_START.test(source)) return "";
  // Code needs no end, and its signs are its own.
  if (/^\s*(?:```|~~~)/.test(source)) return source;
  return remend(source.replace(OPEN_CODE, ""), {
    linkMode: "text-only",
    pendingInlineMarkers: true,
    katex: false,
    htmlTags: false,
  });
}

export function renderBlock(
  source: string,
  references: References,
  isWriting: boolean,
  picture?: (address: string) => Promise<string>,
): VNodeChild[] {
  const text = isWriting ? complete(source) : source;
  const tokens = parser.parse(text, { references: { ...references } });
  markTokens(tokens, text);
  return renderTokens(tokens, undefined, picture);
}

const VOID_TAGS = new Set(["hr", "br"]);

function renderTokens(
  tokens: Token[],
  page?: PageActions,
  picture?: (address: string) => Promise<string>,
): VNodeChild[] {
  const root: VNodeChild[] = [];
  const stack: { token: Token; children: VNodeChild[] }[] = [];
  const push = (node: VNodeChild) => (stack[stack.length - 1]?.children ?? root).push(node);

  for (const token of tokens) {
    if (token.nesting === 1) {
      stack.push({ token, children: [] });
    } else if (token.nesting === -1) {
      const open = stack.pop();
      if (open) push(renderElement(open.token, open.children, page));
    } else {
      push(renderLeaf(token, page, picture));
    }
  }
  return root;
}

function renderElement(token: Token, children: VNodeChild[], page?: PageActions): VNodeChild {
  if (token.hidden) return children; // The paragraph of a tight list item.
  if (token.type === "link_open") {
    return renderLink(String(token.attrGet("href") ?? ""), children, page);
  }
  if (token.type === "table_open") return h(TableBlock, null, () => children);
  if (token.type === "blockquote_open" && token.meta) {
    return h(AlertNote, { kind: (token.meta as { kind: AlertKind }).kind }, () => children);
  }
  const attributes: Record<string, unknown> = {};
  const start = token.attrGet("start");
  if (start !== null) attributes.start = start;
  const heading = token.attrGet("data-heading");
  if (heading !== null) attributes["data-heading"] = heading;
  if (token.type === "list_item_open" && token.meta) {
    const { isChecked, line } = token.meta as { isChecked: boolean; line: number };
    const box = h("input", {
      type: "checkbox",
      class: "check",
      checked: isChecked,
      "aria-label": "Done",
      // A message only shows it. A file decides, and shows it again.
      disabled: !page,
      onClick: (event: Event) => (event.preventDefault(), page?.check(line)),
    });
    return h("li", { class: "task" }, [box, h("div", children)]);
  }
  const align = /text-align:(left|right|center)/.exec(String(token.attrGet("style") ?? ""))?.[1];
  if (align) attributes.style = { textAlign: align };
  return h(token.tag, attributes, children);
}

function renderCode(token: Token, page?: PageActions): VNodeChild {
  const code = token.content.replace(/\n$/, "");
  const { isClosed = true } = (token.meta ?? {}) as { isClosed?: boolean };
  const { language, file } = readInfo(token.info);
  if (language === "mermaid" && isClosed) return h(DiagramBlock, { code });
  // Half of one shows nothing useful, so it waits until it is whole.
  if (language === "chart")
    return isClosed ? h(ChartBlock, { code }) : h(PendingBlock, { label: "Drawing a chart…", isChart: true });
  // Only for what an agent says. In a file, it stays code.
  if (language === "page" && !page) {
    const title = /\btitle="([^"]*)"/.exec(token.info)?.[1] || "Page";
    return isClosed ? h(SealedPage, { code, title }) : h(PendingBlock, { label: `Making “${title}”…` });
  }
  return h(CodeBlock, { code, language, file, hasHead: true, isOpen: !isClosed });
}

const FILE_NAME = /^[^\s=]*[\w-]\.([a-z]\w*)$/i;

/** The words after the fence: a language, a file, or both, as in `ts title="src/app.ts"` and `ts:src/app.ts`. */
function readInfo(info: string): { language?: string; file?: string } {
  const [first = "", ...others] = info.trim().split(/\s+/);
  const title = /\b(?:title|file|filename)=(?:"([^"]+)"|'([^']+)'|(\S+))/.exec(info);
  const named = title?.[1] ?? title?.[2] ?? title?.[3];
  // `12:20:src/app.ts` starts with the lines.
  const [, before = "", path = first] = /^(\d+:\d+|\w*):(.+)$/.exec(first) ?? [];
  const file = named ?? [path, ...others].find((word) => FILE_NAME.test(word));
  const isLanguage = !FILE_NAME.test(path) && !first.includes("=");
  const language = isLanguage ? first : /^[a-z]\w*$/i.test(before) ? before : FILE_NAME.exec(file ?? "")?.[1];
  return { language: language || undefined, file };
}

/** The folder steps back, so that the name of the file stands out. */
function renderPath(path: string): VNodeChild {
  const end = path.lastIndexOf("/") + 1;
  return h("code", [end ? h("span", { class: "folder" }, path.slice(0, end)) : null, path.slice(end)]);
}

function renderLeaf(token: Token, page?: PageActions, picture?: (address: string) => Promise<string>): VNodeChild {
  switch (token.type) {
    case "inline":
      return renderTokens(token.children ?? [], page, picture);
    case "html_inline":
      // The words between other tags are tokens of their own.
      return page && /^<(br|img)\b/i.test(token.content) ? renderHtml(token.content, page) : null;
    case "html_block":
      return page ? renderHtml(token.content, page) : null;
    case "fence":
    case "code_block":
      return renderCode(token, page);
    case "math":
      return h(MathText, { tex: token.content, isDisplay: (token.meta as { isDisplay: boolean }).isDisplay });
    case "code_inline":
      return !page && isFileName(token.content)
        ? h(ExternalLink, { href: token.content }, () => renderPath(token.content))
        : h("code", token.content);
    case "softbreak":
      return "\n";
    case "image":
      return renderPicture(String(token.attrGet("src") ?? ""), token.content, page, picture);
    default:
      return VOID_TAGS.has(token.tag) ? h(token.tag) : token.content;
  }
}
