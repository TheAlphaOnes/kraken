<script setup lang="ts">
import { shallowRef, useTemplateRef } from "vue";
import { Check, Copy } from "reicon-vue";
import ContextMenu, { type MenuItem } from "../ContextMenu.vue";
import IconButton from "../IconButton.vue";

const CONFIRMATION_TIME = 1600;

const table = useTemplateRef<HTMLTableElement>("table");
const menu = shallowRef<{ x: number; y: number } | null>(null);
const button = useTemplateRef<HTMLElement>("button");
const state = shallowRef<"idle" | "copied" | "failed">("idle");

/** The words of each cell, row by row. */
const readRows = () => [...(table.value?.rows ?? [])].map((row) => [...row.cells].map((cell) => cell.innerText.trim()));

const toCsv = (rows: string[][]) =>
  rows
    .map((row) => row.map((cell) => (/[",\n]/.test(cell) ? `"${cell.replace(/"/g, '""')}"` : cell)).join(","))
    .join("\n");

function toMarkdown(rows: string[][]): string {
  const lines = rows.map(
    (row) => `| ${row.map((cell) => cell.replace(/\|/g, "\\|").replace(/\n/g, "<br>")).join(" | ")} |`,
  );
  lines.splice(1, 0, `|${" --- |".repeat(rows[0]?.length ?? 0)}`);
  return lines.join("\n");
}

async function copy(text: string) {
  try {
    await navigator.clipboard.writeText(text);
    state.value = "copied";
  } catch {
    state.value = "failed";
  }
  window.setTimeout(() => (state.value = "idle"), CONFIRMATION_TIME);
}

const items: MenuItem[] = [
  { label: "Copy as Markdown", run: () => copy(toMarkdown(readRows())) },
  { label: "Copy as CSV", run: () => copy(toCsv(readRows())) },
];

function openMenu(event: MouseEvent) {
  const { left, bottom } = (event.currentTarget as HTMLElement).getBoundingClientRect();
  menu.value = { x: left, y: bottom + 4 };
}

function closeMenu(cancelled: boolean) {
  menu.value = null;
  if (cancelled) button.value?.querySelector("button")?.focus();
}
</script>

<template>
  <div class="table-block">
    <div class="scroller" tabindex="0" role="group" aria-label="Table">
      <table ref="table">
        <slot />
      </table>
    </div>
    <span ref="button" class="tools" :class="{ open: menu }">
      <IconButton
        small
        :icon="state === 'copied' ? Check : Copy"
        :label="state === 'copied' ? 'Copied' : state === 'failed' ? 'Could not copy. Try again' : 'Copy table'"
        aria-haspopup="menu"
        @click="openMenu"
      />
    </span>
    <ContextMenu v-if="menu" v-bind="menu" :items="items" label="Copy table" @close="closeMenu" />
  </div>
</template>

<style scoped>
.table-block {
  position: relative;
  min-width: 0;
}

.scroller {
  overflow-x: auto;
}

.tools {
  position: absolute;
  top: 2px;
  right: 0;
  border-radius: var(--radius-small);
  background: var(--bg-panel); /* A wide table passes below it. */
  opacity: 0;
  transition: opacity var(--duration-fast) var(--ease-out);
}

.table-block:is(:hover, :focus-within) > .tools,
.tools.open {
  opacity: 1;
}
</style>
