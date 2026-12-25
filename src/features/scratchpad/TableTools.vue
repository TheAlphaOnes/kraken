<script setup lang="ts">
import { onBeforeUnmount, onMounted, shallowRef } from "vue";
import type { Editor } from "@tiptap/core";
import { Add, MoreH, Trash } from "reicon-vue";
import ContextMenu, { type MenuItem } from "../../ui/ContextMenu.vue";

/** The edges of a table add to it, and its menu removes. It lies over the notes and scrolls with them. */
const { editor, area } = defineProps<{ editor: Editor; area: HTMLElement }>();

type Chain = ReturnType<Editor["chain"]>;

/** The table under the pointer, or else the one with the cursor. */
let table: HTMLTableElement | null = null;
let hovered: HTMLTableElement | null = null;
const place = shallowRef<{ left: number; top: number; width: number; height: number } | null>(null);
const menu = shallowRef<{ x: number; y: number } | null>(null);

function cursorCell(): HTMLTableCellElement | null {
  const { node } = editor.view.domAtPos(editor.state.selection.from);
  const element = node instanceof Element ? node : node.parentElement;
  return element?.closest<HTMLTableCellElement>("td, th") ?? null;
}

function update() {
  if (editor.isDestroyed) return;
  if (hovered && !area.contains(hovered)) hovered = null;
  const own = editor.isFocused || menu.value ? (cursorCell()?.closest("table") ?? null) : null;
  table = menu.value ? own : (hovered ?? own);
  if (!table) return void (place.value = null);
  const box = table.getBoundingClientRect();
  const around = area.getBoundingClientRect();
  const next = {
    left: box.left - around.left,
    top: box.top - around.top + area.scrollTop,
    width: box.width,
    height: box.height,
  };
  if (JSON.stringify(next) !== JSON.stringify(place.value)) place.value = next;
}

/** Puts the cursor in a cell, because every change of a table begins there. */
function goTo(cell: Element | null | undefined): Chain {
  const chain = editor.chain().focus(undefined, { scrollIntoView: false });
  return cell ? chain.setTextSelection(editor.view.posAtDOM(cell, 0) + 1) : chain;
}
const lastOf = (row: HTMLTableRowElement | undefined) => row?.cells[row.cells.length - 1];
const addColumn = () => table && goTo(lastOf(table.rows[0])).addColumnAfter().run();
const addRow = () =>
  table &&
  goTo(lastOf(table.rows[table.rows.length - 1]))
    .addRowAfter()
    .run();

const change = (apply: (chain: Chain) => Chain) => () => void apply(editor.chain().focus()).run();
const items: MenuItem[] = [
  { label: "Add a row above", icon: Add, run: change((chain) => chain.addRowBefore()) },
  { label: "Add a row below", icon: Add, run: change((chain) => chain.addRowAfter()) },
  { label: "Add a column before", icon: Add, run: change((chain) => chain.addColumnBefore()) },
  { label: "Add a column after", icon: Add, run: change((chain) => chain.addColumnAfter()) },
  { label: "Delete this row", icon: Trash, run: change((chain) => chain.deleteRow()) },
  { label: "Delete this column", icon: Trash, run: change((chain) => chain.deleteColumn()) },
  { label: "Delete the table", icon: Trash, isDanger: true, run: change((chain) => chain.deleteTable()) },
];

function openMenu(event: MouseEvent) {
  // It is about the cell with the cursor. Without one, about the first.
  if (cursorCell()?.closest("table") !== table) goTo(table?.rows[0]?.cells[0]).run();
  const { left, bottom } = (event.currentTarget as HTMLElement).getBoundingClientRect();
  menu.value = { x: left, y: bottom + 4 };
}

function openAtCell(event: MouseEvent) {
  const cell = (event.target as Element).closest("td, th");
  if (!cell) return;
  event.preventDefault();
  goTo(cell).run();
  menu.value = { x: event.clientX, y: event.clientY };
  update();
}

function closeMenu(isCancelled: boolean) {
  menu.value = null;
  if (isCancelled) editor.commands.focus();
  update();
}

function point(event: PointerEvent) {
  const target = event.target as Element;
  if (target.closest(".table-tools")) return;
  hovered = target.closest("table");
  update();
}
function leave() {
  hovered = null;
  update();
}

// After the page has changed, because the place comes from it.
const updateSoon = () => requestAnimationFrame(update);
const resizes = new ResizeObserver(update);
onMounted(() => {
  editor.on("transaction", updateSoon).on("focus", updateSoon).on("blur", updateSoon);
  resizes.observe(area);
  area.addEventListener("pointermove", point);
  area.addEventListener("pointerleave", leave);
  area.addEventListener("contextmenu", openAtCell);
});
onBeforeUnmount(() => {
  editor.off("transaction", updateSoon).off("focus", updateSoon).off("blur", updateSoon);
  resizes.disconnect();
  area.removeEventListener("pointermove", point);
  area.removeEventListener("pointerleave", leave);
  area.removeEventListener("contextmenu", openAtCell);
});
</script>

<template>
  <!-- Pressing the mouse here must not take the focus out of the notes. -->
  <div
    v-if="place"
    class="table-tools"
    :style="{ left: `${place.left}px`, top: `${place.top}px`, width: `${place.width}px`, height: `${place.height}px` }"
    @mousedown.prevent
  >
    <button type="button" class="edge column" aria-label="Add a column" title="Add a column" @click="addColumn">
      <Add :size="12" aria-hidden="true" />
    </button>
    <button type="button" class="edge row" aria-label="Add a row" title="Add a row" @click="addRow">
      <Add :size="12" aria-hidden="true" />
    </button>
    <button
      type="button"
      class="more"
      aria-label="Change the table"
      title="Change the table"
      aria-haspopup="menu"
      @click="openMenu"
    >
      <MoreH :size="14" aria-hidden="true" />
    </button>
  </div>
  <ContextMenu v-if="menu" v-bind="menu" :items="items" label="Table" @close="closeMenu" />
</template>

<style scoped>
.table-tools {
  position: absolute;
  pointer-events: none;
}

.edge,
.more {
  position: absolute;
  display: grid;
  place-items: center;
  padding: 0;
  border: 0;
  border-radius: var(--radius-small);
  background: var(--bg-hover);
  color: var(--text-tertiary);
  pointer-events: auto;
  transition:
    color var(--duration-fast) var(--ease-out),
    background-color var(--duration-fast) var(--ease-out);
}

.edge:is(:hover, :focus-visible),
.more:is(:hover, :focus-visible) {
  background: var(--bg-selected);
  color: var(--text-primary);
}

.column {
  inset: 0 -15px 0 auto;
  width: 13px;
}

.row {
  inset: auto 0 -18px;
  height: 16px;
}

/* On the edge, so that it hides no words. */
.more {
  top: -9px;
  right: var(--space-1);
  width: 26px;
  height: 18px;
  background: var(--bg-raised);
}
</style>
