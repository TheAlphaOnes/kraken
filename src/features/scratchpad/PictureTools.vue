<script setup lang="ts">
import { onBeforeUnmount, onMounted, shallowRef } from "vue";
import type { Editor } from "@tiptap/core";
import { NodeSelection, type Transaction } from "@tiptap/pm/state";
import { Maximize, MoreH, Trash } from "reicon-vue";
import ContextMenu, { type MenuItem } from "../../ui/ContextMenu.vue";
import IconButton from "../../ui/IconButton.vue";
import ImageViewer from "../../ui/ImageViewer.vue";

/** Shows a picture large, changes its width and removes it. It lies over the notes and scrolls with them. */
const { editor, area } = defineProps<{ editor: Editor; area: HTMLElement }>();

/** In percent of the notes. */
const LEAST = 15;
const WHOLE = 100;
const KEY_STEP = 5;
/** A smaller one has only its menu, which has all of it. */
const ROOM_FOR_TWO = 80;

/**
 * Where the picture stands in the notes: the one under the pointer, or else the one that is chosen. Not its element,
 * because each new width makes another one.
 */
let at: number | null = null;
let hovered: number | null = null;
const place = shallowRef<{ left: number; top: number; width: number; height: number } | null>(null);
const width = shallowRef(WHOLE);
const menu = shallowRef<{ x: number; y: number } | null>(null);
const shown = shallowRef<{ source: string; name: string } | null>(null);
const drag = shallowRef<{ x: number; from: number; last: number; before: number | null; whole: number } | null>(null);

function chosen(): number | null {
  const { selection } = editor.state;
  return selection instanceof NodeSelection && selection.node.type.name === "image" ? selection.from : null;
}

function pictureAt(position: number | null): HTMLImageElement | null {
  const element = position === null ? null : editor.view.nodeDOM(position);
  return element instanceof HTMLImageElement ? element : null;
}

function update() {
  if (editor.isDestroyed) return;
  // What is open or dragged stays with its picture.
  if (!menu.value && !drag.value) at = hovered ?? chosen();
  const picture = pictureAt(at);
  if (!picture) return void (place.value = null);
  const box = picture.getBoundingClientRect();
  const around = area.getBoundingClientRect();
  const next = {
    left: box.left - around.left,
    top: box.top - around.top + area.scrollTop,
    width: box.width,
    height: box.height,
  };
  if (JSON.stringify(next) !== JSON.stringify(place.value)) place.value = next;
  width.value = Math.round((100 * box.width) / wholeWidth(picture));
}

/** Of the line that the picture stands in, such as the one of a list. */
function wholeWidth(of: HTMLImageElement): number {
  const line = of.parentElement!;
  const { paddingLeft, paddingRight } = getComputedStyle(line);
  return line.clientWidth - parseFloat(paddingLeft) - parseFloat(paddingRight);
}

const positionOf = (target: EventTarget | null) =>
  target instanceof HTMLImageElement ? editor.view.posAtDOM(target, 0) : null;

function setWidth(value: number | null, isUndone = true) {
  if (at === null || !pictureAt(at)) return;
  const change = editor.state.tr.setNodeAttribute(at, "width", value);
  editor.view.dispatch(change.setMeta("addToHistory", isUndone));
}
const inBounds = (value: number) => Math.round(Math.min(WHOLE, Math.max(LEAST, value)));

function startDrag(event: PointerEvent) {
  const picture = pictureAt(at);
  if (!picture || event.button !== 0) return;
  (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
  const before = editor.state.doc.nodeAt(at!)?.attrs.width ?? null;
  drag.value = { x: event.clientX, from: width.value, last: width.value, before, whole: wholeWidth(picture) };
}
function moveDrag(event: PointerEvent) {
  if (!drag.value) return;
  const { x, from, last, whole } = drag.value;
  const next = inBounds(from + (100 * (event.clientX - x)) / whole);
  if (next === last) return;
  drag.value.last = next;
  setWidth(next, false);
}
function endDrag(event: PointerEvent) {
  if (!drag.value) return;
  const { before, from, last } = drag.value;
  if (last !== from) {
    // One undo takes back the whole way, and not each part of it.
    setWidth(before, false);
    if (event.type === "pointerup") setWidth(last);
  }
  drag.value = null;
  update();
}
function pressHandle(event: KeyboardEvent) {
  const by = { ArrowRight: KEY_STEP, ArrowLeft: -KEY_STEP }[event.key];
  if (!by) return;
  event.preventDefault();
  setWidth(inBounds(width.value + by));
}

function showLarge() {
  const picture = pictureAt(at);
  if (picture) shown.value = { source: picture.src, name: picture.alt || "Picture" };
}
function remove() {
  if (at === null || !pictureAt(at)) return;
  editor
    .chain()
    .focus(undefined, { scrollIntoView: false })
    .deleteRange({ from: at, to: at + 1 })
    .run();
}

const items: MenuItem[] = [
  { label: "Show large", icon: Maximize, run: showLarge },
  { label: "Small", startsGroup: true, run: () => setWidth(33) },
  { label: "Half the width", run: () => setWidth(50) },
  { label: "Full width", run: () => setWidth(WHOLE) },
  { label: "Its own size", run: () => setWidth(null) },
  { label: "Delete the picture", icon: Trash, isDanger: true, startsGroup: true, run: remove },
];

function openMenu(event: MouseEvent) {
  const { left, bottom } = (event.currentTarget as HTMLElement).getBoundingClientRect();
  menu.value = { x: left, y: bottom + 4 };
}
function openAtPicture(event: MouseEvent) {
  const position = positionOf(event.target);
  if (position === null) return;
  event.preventDefault();
  hovered = position;
  update();
  menu.value = { x: event.clientX, y: event.clientY };
}
function closeMenu(isCancelled: boolean) {
  menu.value = null;
  if (isCancelled) editor.commands.focus(undefined, { scrollIntoView: false });
  updateSoon();
}

function point(event: PointerEvent) {
  const target = event.target as Element;
  if (target.closest(".picture-tools")) return;
  hovered = positionOf(target);
  update();
}
function leave() {
  hovered = null;
  update();
}
function openOnDouble(event: MouseEvent) {
  const position = positionOf(event.target);
  if (position === null) return;
  hovered = position;
  update();
  showLarge();
}
function press(event: KeyboardEvent) {
  if ((event.key !== "Enter" && event.key !== " ") || !editor.isFocused || chosen() === null) return;
  // Else the picture would be replaced by a new line.
  event.preventDefault();
  event.stopPropagation();
  at = chosen();
  showLarge();
}

// After the page has changed, because the place comes from it.
const updateSoon = () => requestAnimationFrame(update);
/** What is written above a picture moves it. */
function follow({ transaction: { mapping } }: { transaction: Transaction }) {
  const moved = (position: number | null) => {
    const result = position === null ? null : mapping.mapResult(position);
    return !result || result.deletedAfter ? null : result.pos;
  };
  at = moved(at);
  hovered = moved(hovered);
  updateSoon();
}
const resizes = new ResizeObserver(update);
onMounted(() => {
  editor.on("transaction", follow).on("focus", updateSoon).on("blur", updateSoon);
  resizes.observe(area);
  area.addEventListener("pointermove", point);
  area.addEventListener("pointerleave", leave);
  area.addEventListener("contextmenu", openAtPicture);
  area.addEventListener("dblclick", openOnDouble);
  area.addEventListener("keydown", press, { capture: true });
});
onBeforeUnmount(() => {
  editor.off("transaction", follow).off("focus", updateSoon).off("blur", updateSoon);
  resizes.disconnect();
  area.removeEventListener("pointermove", point);
  area.removeEventListener("pointerleave", leave);
  area.removeEventListener("contextmenu", openAtPicture);
  area.removeEventListener("dblclick", openOnDouble);
  area.removeEventListener("keydown", press, { capture: true });
});
</script>

<template>
  <!-- Pressing the mouse here must not take the focus out of the notes. -->
  <div
    v-if="place"
    class="picture-tools"
    :style="{ left: `${place.left}px`, top: `${place.top}px`, width: `${place.width}px`, height: `${place.height}px` }"
    @mousedown.prevent
  >
    <div class="buttons">
      <IconButton v-if="place.width >= ROOM_FOR_TWO" small :icon="Maximize" label="Show large" @click="showLarge" />
      <IconButton small :icon="MoreH" label="Change the picture" aria-haspopup="menu" @click="openMenu" />
    </div>
    <div
      class="handle"
      role="slider"
      tabindex="0"
      aria-label="Width of the picture"
      title="Drag to change the width"
      :aria-valuemin="LEAST"
      :aria-valuemax="WHOLE"
      :aria-valuenow="width"
      :class="{ dragged: drag }"
      @pointerdown="startDrag"
      @pointermove="moveDrag"
      @pointerup="endDrag"
      @pointercancel="endDrag"
      @keydown="pressHandle"
    />
  </div>
  <ContextMenu v-if="menu" v-bind="menu" :items="items" label="Picture" @close="closeMenu" />
  <ImageViewer v-if="shown" v-bind="shown" @close="shown = null" />
</template>

<style scoped>
.picture-tools {
  position: absolute;
  pointer-events: none;
}

/* On a surface of its own, because a picture can have any color. */
.buttons {
  position: absolute;
  top: var(--space-1);
  right: var(--space-3);
  display: flex;
  border-radius: var(--radius-medium);
  background: var(--bg-raised);
  box-shadow: var(--shadow-panel);
  pointer-events: auto;
  animation: appear var(--duration-fast) var(--ease-out);
}

@keyframes appear {
  from {
    opacity: 0;
  }
}

.handle {
  position: absolute;
  top: 0;
  right: 0;
  bottom: 0;
  width: 10px;
  border-radius: var(--radius-small);
  cursor: ew-resize;
  pointer-events: auto;
  touch-action: none;
}

.handle::after {
  content: "";
  position: absolute;
  top: 50%;
  right: 3px;
  width: 4px;
  height: min(32px, 50%);
  border-radius: 2px;
  background: var(--text-primary);
  box-shadow: 0 0 0 1px var(--bg-root);
  transform: translateY(-50%);
  opacity: 0.7;
  transition: opacity var(--duration-fast) var(--ease-out);
}

.handle:is(:hover, :focus-visible, .dragged)::after {
  opacity: 1;
}
</style>
