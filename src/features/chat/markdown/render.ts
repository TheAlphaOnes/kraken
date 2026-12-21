import { h, type VNodeChild } from "vue";
import MarkdownIt, { type Token } from "markdown-it";
import CodeBlock from "./CodeBlock.vue";
import ExternalLink from "./ExternalLink.vue";

// Raw HTML stays text. Everything becomes Vue nodes, so no markup is injected.
const parser = new MarkdownIt({ html: false, linkify: true });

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
  return renderTokens(parser.parse(source, {}));
}

const VOID_TAGS = new Set(["hr", "br"]);

function renderTokens(tokens: Token[]): VNodeChild[] {
  const root: VNodeChild[] = [];
  const stack: { token: Token; children: VNodeChild[] }[] = [];
  const push = (node: VNodeChild) => (stack[stack.length - 1]?.children ?? root).push(node);

  for (const token of tokens) {
    if (token.nesting === 1) {
      stack.push({ token, children: [] });
    } else if (token.nesting === -1) {
      const open = stack.pop();
      if (open) push(renderElement(open.token, open.children));
    } else {
      push(renderLeaf(token));
    }
  }
  return root;
}

function renderElement(token: Token, children: VNodeChild[]): VNodeChild {
  if (token.hidden) return children; // The paragraph of a tight list item.
  if (token.type === "link_open") {
    return h(ExternalLink, { href: String(token.attrGet("href") ?? "") }, () => children);
  }
  if (token.type === "table_open") return h("div", { class: "table" }, [h("table", children)]);
  const attributes: Record<string, unknown> = {};
  const start = token.attrGet("start");
  if (start !== null) attributes.start = start;
  const align = /text-align:(left|right|center)/.exec(String(token.attrGet("style") ?? ""))?.[1];
  if (align) attributes.style = { textAlign: align };
  return h(token.tag, attributes, children);
}

function renderLeaf(token: Token): VNodeChild {
  switch (token.type) {
    case "inline":
      return renderTokens(token.children ?? []);
    case "fence":
    case "code_block":
      return h(CodeBlock, {
        code: token.content.replace(/\n$/, ""),
        language: token.info.trim().split(/\s+/)[0] || undefined,
      });
    case "code_inline":
      return h("code", token.content);
    case "softbreak":
      return "\n";
    case "image": {
      // Not loaded by itself, because that would tell its server about the user.
      const source = String(token.attrGet("src") ?? "");
      return h(ExternalLink, { href: source }, () => token.content || source);
    }
    default:
      return VOID_TAGS.has(token.tag) ? h(token.tag) : token.content;
  }
}
