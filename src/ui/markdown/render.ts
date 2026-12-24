import { h, type VNodeChild } from "vue";
import MarkdownIt, { type Token } from "markdown-it";
import CodeBlock from "./CodeBlock.vue";
import ExternalLink from "./ExternalLink.vue";
import { isFileName } from "./local-links";
import LocalPicture from "./LocalPicture.vue";

// Raw HTML stays text. Everything becomes Vue nodes, so no markup is injected.
const parser = new MarkdownIt({ html: false, linkify: true });
/** For files, which often have raw HTML. */
const pageParser = new MarkdownIt({ html: true, linkify: true });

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
  markTasks(tokens);
  const body = renderTokens(tokens, page);
  return front ? [h(CodeBlock, { code: front[1], language: "yaml" }), ...body] : body;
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
  if (!page || !isLocal(href)) return h(ExternalLink, { href }, () => children);
  const onClick = (event: Event) => (event.preventDefault(), page.open(href));
  return h("a", { href, title: href, onClick }, children);
}

/** One of the web is not loaded by itself, because that would tell its server about the user. */
function renderPicture(source: string, name: string, page?: PageActions): VNodeChild {
  if (page && isLocal(source)) return h(LocalPicture, { source, name, load: page.picture });
  return h(ExternalLink, { href: source }, () => name || source);
}

/**
 * Splits markdown into its top blocks. While a reply streams in, only the last
 * block changes, and the others do not render again.
 */
export function splitBlocks(source: string): string[] {
  const lines = source.split("\n");
  const starts = parser
    .parse(source, {})
    .flatMap((token) => (token.level === 0 && token.nesting >= 0 && token.map ? [token.map[0]] : []));
  return starts.map((start, i) => lines.slice(start, starts[i + 1]).join("\n"));
}

export function renderBlock(source: string): VNodeChild[] {
  const tokens = parser.parse(source, {});
  markTasks(tokens);
  return renderTokens(tokens);
}

const VOID_TAGS = new Set(["hr", "br"]);

function renderTokens(tokens: Token[], page?: PageActions): VNodeChild[] {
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
      push(renderLeaf(token, page));
    }
  }
  return root;
}

function renderElement(token: Token, children: VNodeChild[], page?: PageActions): VNodeChild {
  if (token.hidden) return children; // The paragraph of a tight list item.
  if (token.type === "link_open") {
    return renderLink(String(token.attrGet("href") ?? ""), children, page);
  }
  if (token.type === "table_open") return h("div", { class: "table" }, [h("table", children)]);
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

function renderLeaf(token: Token, page?: PageActions): VNodeChild {
  switch (token.type) {
    case "inline":
      return renderTokens(token.children ?? [], page);
    case "html_inline":
      // The words between other tags are tokens of their own.
      return page && /^<(br|img)\b/i.test(token.content) ? renderHtml(token.content, page) : null;
    case "html_block":
      return page ? renderHtml(token.content, page) : null;
    case "fence":
    case "code_block":
      return h(CodeBlock, {
        code: token.content.replace(/\n$/, ""),
        language: token.info.trim().split(/\s+/)[0] || undefined,
      });
    case "code_inline":
      return !page && isFileName(token.content)
        ? h(ExternalLink, { href: token.content }, () => h("code", token.content))
        : h("code", token.content);
    case "softbreak":
      return "\n";
    case "image":
      return renderPicture(String(token.attrGet("src") ?? ""), token.content, page);
    default:
      return VOID_TAGS.has(token.tag) ? h(token.tag) : token.content;
  }
}
