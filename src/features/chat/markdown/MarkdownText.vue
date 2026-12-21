<script setup lang="ts">
import { computed, type FunctionalComponent } from "vue";
import { renderBlock, splitBlocks } from "./render";

const { source } = defineProps<{ source: string }>();

const blocks = computed(() => splitBlocks(source));

const Block: FunctionalComponent<{ source: string }> = (props) => renderBlock(props.source);
Block.props = ["source"];
</script>

<template>
  <div class="markdown">
    <!-- Blocks only ever get added at the end, so the position identifies them. -->
    <Block v-for="(block, i) in blocks" :key="i" :source="block" />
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

.markdown :deep(:is(h1, h2, h3, h4, h5, h6)) {
  padding-top: var(--space-2);
  font-size: var(--text-body);
  font-weight: 650;
  line-height: 1.35;
}

.markdown :deep(:is(h1, h2)) {
  font-size: var(--text-heading);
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
  color: var(--accent);
  text-decoration-color: var(--border-strong);
  text-underline-offset: 3px;
  cursor: pointer;
}

.markdown :deep(a:hover) {
  text-decoration-color: currentColor;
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

.markdown :deep(.table) {
  overflow-x: auto;
}

.markdown :deep(table) {
  border-collapse: collapse;
  font-variant-numeric: tabular-nums;
}

.markdown :deep(:is(th, td)) {
  padding: var(--space-2) var(--space-4) var(--space-2) 0;
  border-bottom: 1px solid var(--border-default);
  text-align: left;
}

.markdown :deep(th) {
  color: var(--text-secondary);
  font-size: var(--text-small);
  font-weight: 600;
}
</style>
