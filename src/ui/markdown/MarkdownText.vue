<script setup lang="ts">
import { computed, inject, type FunctionalComponent } from "vue";
import { PICTURE_LOCAL } from "./local-links";
import { createSplitter, renderBlock, renderPage, type PageActions, type References } from "./render";

const { source, page, isWriting } = defineProps<{
  source: string;
  /** For a whole file and not a message. */
  page?: PageActions;
  /** An agent still adds to it. */
  isWriting?: boolean;
}>();

/** A chat provides this, so that a picture that a reply names shows in the thread. */
const picture = inject(PICTURE_LOCAL, null) ?? undefined;
const split = createSplitter();
const blocks = computed(() => (page ? { sources: [], references: {} } : split(source)));
/** Those that come later appear softly. The earlier ones are there when a chat opens. */
const firstCount = blocks.value.sources.length;

interface BlockProps {
  source: string;
  references: References;
  isWriting: boolean;
}
const Block: FunctionalComponent<BlockProps> = (props) => {
  const nodes = renderBlock(props.source, props.references, props.isWriting, picture);
  // A single node takes the class of its block.
  return nodes.length > 1 ? nodes : (nodes[0] ?? null);
};
Block.props = ["source", "references", "isWriting"];
const Page: FunctionalComponent = () => page && renderPage(source, page);
</script>

<template>
  <div class="markdown" :class="{ page }">
    <Page v-if="page" />
    <!-- Blocks only ever get added at the end, so the position identifies them. -->
    <Block
      v-for="(block, i) in blocks.sources"
      :key="i"
      :class="{ fresh: i >= firstCount }"
      :source="block"
      :references="blocks.references"
      :is-writing="!!isWriting && i === blocks.sources.length - 1"
    />
  </div>
</template>

<style scoped>
.markdown {
  display: grid;
  gap: var(--space-3);
  min-width: 0;
  line-height: 1.6;
  overflow-wrap: anywhere;
}

.markdown > :deep(*) {
  min-width: 0;
}

.markdown :deep(:is(p, h1, h2, h3, h4, h5, h6, ul, ol, blockquote)) {
  margin: 0;
}

/* Closer to what it is about than to what came before. */
.markdown :deep(:is(h1, h2, h3, h4, h5, h6)) {
  margin-bottom: calc(-1 * var(--space-1));
  padding-top: var(--space-2);
  font-size: var(--text-body);
  font-weight: 650;
  line-height: 1.35;
}

.markdown > :deep(:is(h1, h2, h3, h4, h5, h6):first-child) {
  padding-top: 0;
}

.markdown :deep(h1) {
  font-size: var(--text-subtitle);
}

.markdown :deep(h2) {
  font-size: var(--text-heading);
}

.markdown :deep(:is(h5, h6)) {
  color: var(--text-secondary);
  font-size: var(--text-small);
}

.fresh {
  animation: appear 0.3s var(--ease-out);
}

@keyframes appear {
  from {
    opacity: 0;
  }
}

.page {
  gap: var(--space-4);
}

/* A picture in a reply stays smaller than a whole file page, so it does not push the answer away. */
.markdown:not(.page) :deep(img.picture) {
  width: auto;
  height: auto;
  max-width: min(100%, 30rem);
  max-height: 30rem;
  object-fit: contain;
}

/* A file has more levels than a message, and its first line is its title. */
.page :deep(:is(h1, h2, h3)) {
  padding-top: var(--space-3);
  letter-spacing: -0.01em;
}

.page :deep(h1) {
  font-size: var(--text-title);
}

.page :deep(h2) {
  font-size: var(--text-subtitle);
}

.page :deep(h3) {
  font-size: var(--text-heading);
}

.markdown :deep(.task) {
  display: flex;
  gap: var(--space-2);
  margin-left: calc(-1 * var(--space-6) + 2px);
  list-style: none;
}

.markdown :deep(.task > div) {
  flex: 1;
  min-width: 0;
}

.markdown :deep(.check) {
  flex: none;
  width: 14px;
  height: 14px;
  margin: 5px 0 0;
  accent-color: var(--accent);
}

.markdown :deep(:is(ul, ol)) {
  padding-left: var(--space-6);
}

.markdown :deep(li + li),
.markdown :deep(li > :is(ul, ol)) {
  margin-top: var(--space-1);
}

.markdown :deep(li::marker) {
  color: var(--text-secondary);
  font-variant-numeric: tabular-nums;
}

.markdown :deep(strong) {
  font-weight: 650;
}

.markdown :deep(:not(pre) > code) {
  padding: 1px 5px;
  border-radius: var(--radius-small);
  background: var(--bg-hover);
  font: 0.88em var(--font-mono);
}

.markdown :deep(a) {
  color: var(--accent-text);
  text-decoration: none;
  text-underline-offset: 3px;
  cursor: pointer;
}

.markdown :deep(a:is(:hover, :focus-visible)) {
  text-decoration: underline;
}

/* A file. Its icon marks it, so it needs no color of a link. */
.markdown :deep(a.local) {
  color: inherit;
}

/* The icon stays with its name when a line ends. */
.markdown :deep(a.local:has(> code)) {
  display: inline-block;
}

.markdown :deep(a.local > code) {
  padding-inline: 0;
  background: none;
}

.markdown :deep(.folder) {
  color: var(--text-secondary);
}

/* Several paragraphs in a list item, a quote or a note. */
.markdown :deep(:is(li:not(.task), blockquote) > * + *:not(ul, ol)) {
  margin-top: var(--space-2);
}

.markdown :deep(blockquote) {
  padding-left: var(--space-3);
  border-left: 2px solid var(--border-strong);
  color: var(--text-secondary);
}

.markdown :deep(hr) {
  width: 100%;
  margin: var(--space-2) 0;
  border: 0;
  border-top: 1px solid var(--border-default);
}

/* Wide tables scroll, so that no column gets too narrow to read. */
.markdown :deep(table) {
  width: max-content;
  border-collapse: collapse;
  font-variant-numeric: tabular-nums;
}

.markdown :deep(:is(th, td)) {
  padding: var(--space-2) var(--space-4) var(--space-2) 0;
  border-bottom: 1px solid var(--border-default);
  text-align: left;
  vertical-align: top;
  max-width: 24rem;
  overflow-wrap: break-word;
}

.markdown :deep(tr:last-child > td) {
  border-bottom: 0;
}

.markdown :deep(th) {
  color: var(--text-secondary);
  font-size: var(--text-small);
  font-weight: 600;
}
</style>
