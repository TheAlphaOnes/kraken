<script setup lang="ts">
import { onBeforeUnmount, onMounted, shallowRef, useTemplateRef } from "vue";
import { ChatPlus, Reply } from "reicon-vue";
import { useCover } from "../../ui/covers";
import { selectedIn, toPassage } from "./passages";
import type { Mention, Message } from "./conversation";

/** What the user can do with the words that they selected in a message. It stands at the selection. */
const { list, scroller, messageAt, canAskAside } = defineProps<{
  list: HTMLElement | null;
  scroller: HTMLElement | null;
  messageAt: (index: number) => Message | undefined;
  canAskAside: boolean;
}>();
const emit = defineEmits<{ ask: [passage: Mention]; askAside: [passage: Mention] }>();

/** From the selection, and from the edges of the chat. */
const GAP = 6;
const EDGE = 8;

const bar = useTemplateRef<HTMLElement>("bar");
useCover(bar);
const place = shallowRef<{ left: number; top: number } | null>(null);
let isPressed = false;
let frame = 0;

function look() {
  cancelAnimationFrame(frame);
  frame = requestAnimationFrame(() => (place.value = isPressed ? null : find()));
}

/** Above the selection, or below it where there is no room. Null when it cannot be seen. */
function find(): { left: number; top: number } | null {
  const box = bar.value;
  const found = list && selectedIn(list);
  if (!box || !scroller || !found) return null;
  const lines = [...found.range.getClientRects()].filter(({ width }) => width > 0);
  const room = scroller.getBoundingClientRect();
  const origin = box.offsetParent!.getBoundingClientRect();
  const seen = lines.filter(({ top, bottom }) => bottom > room.top && top < room.bottom);
  if (seen.length === 0) return null;
  const [first, last] = [seen[0], seen[seen.length - 1]];
  const above = first.top - GAP - box.offsetHeight;
  const below = Math.min(last.bottom + GAP, room.bottom - box.offsetHeight - EDGE);
  const middle = first.left + first.width / 2 - box.offsetWidth / 2;
  const left = Math.max(room.left + EDGE, Math.min(room.right - box.offsetWidth - EDGE, middle));
  return { left: left - origin.left, top: (above >= room.top ? above : below) - origin.top };
}

function take(action: "ask" | "askAside") {
  const found = list && selectedIn(list);
  const message = found && messageAt([...list.children].indexOf(found.message));
  if (!found || !message) return;
  const passage = toPassage(message, found.message, found.range);
  dismiss();
  if (action === "ask") emit("ask", passage);
  else emit("askAside", passage);
}

function dismiss() {
  window.getSelection()?.removeAllRanges();
  place.value = null;
}

/** Before the chat, where Escape stops the agent. */
function handleKey(event: KeyboardEvent) {
  if (!place.value || event.isComposing || document.querySelector("dialog[open], [role=menu]")) return;
  const isInField = (event.target as Element).closest("button, a, input, textarea, [contenteditable]");
  if (event.key === "Escape") dismiss();
  else if (event.key === "Enter" && !isInField) take(event.shiftKey && canAskAside ? "askAside" : "ask");
  else return;
  event.preventDefault();
  event.stopPropagation();
}

const press = (event: PointerEvent) => {
  if (bar.value?.contains(event.target as Node)) return;
  isPressed = true;
  place.value = null;
};
const release = () => {
  isPressed = false;
  look();
};

const sizes = new ResizeObserver(look);
onMounted(() => {
  document.addEventListener("selectionchange", look);
  window.addEventListener("keydown", handleKey, true);
  window.addEventListener("pointerdown", press, true);
  window.addEventListener("pointerup", release, true);
  window.addEventListener("pointercancel", release, true);
  // Also the one of a wide table or of code.
  window.addEventListener("scroll", look, { capture: true, passive: true });
  if (scroller) sizes.observe(scroller);
});
onBeforeUnmount(() => {
  cancelAnimationFrame(frame);
  sizes.disconnect();
  document.removeEventListener("selectionchange", look);
  window.removeEventListener("keydown", handleKey, true);
  window.removeEventListener("pointerdown", press, true);
  window.removeEventListener("pointerup", release, true);
  window.removeEventListener("pointercancel", release, true);
  window.removeEventListener("scroll", look, { capture: true });
});
</script>

<template>
  <!-- A press would clear the selection. -->
  <div
    ref="bar"
    class="bar"
    :class="{ shown: place }"
    :style="place ? { left: `${place.left}px`, top: `${place.top}px` } : undefined"
    role="toolbar"
    aria-label="Selected words"
    @mousedown.prevent
  >
    <button type="button" class="action" title="Tags it in the message box (Enter)" @click="take('ask')">
      <Reply :size="14" aria-hidden="true" />
      Ask about this
    </button>
    <button
      v-if="canAskAside"
      type="button"
      class="action"
      title="In a side chat, while this one goes on (Shift+Enter)"
      @click="take('askAside')"
    >
      <ChatPlus :size="14" aria-hidden="true" />
      Ask aside
    </button>
  </div>
</template>

<style scoped>
/* Always there, so that its size is known before it has a place. */
.bar {
  position: absolute;
  top: 0;
  left: 0;
  z-index: 2;
  display: flex;
  gap: 2px;
  padding: 3px;
  border-radius: var(--radius-medium);
  background: var(--bg-raised);
  box-shadow: var(--shadow-overlay);
  visibility: hidden;
  opacity: 0;
}

/* It only fades in. To go with a fade, it would have to stay over what the user does next. */
.bar.shown {
  visibility: visible;
  opacity: 1;
  transition: opacity var(--duration-fast) var(--ease-out);
}

.action {
  display: flex;
  align-items: center;
  gap: 6px;
  height: 28px;
  padding-inline: var(--space-2);
  border: 0;
  border-radius: var(--radius-small);
  background: none;
  color: var(--text-secondary);
  font: inherit;
  font-size: var(--text-small);
  white-space: nowrap;
  transition:
    color var(--duration-fast) var(--ease-out),
    background-color var(--duration-fast) var(--ease-out);
}

.action:is(:hover, :focus-visible) {
  background: var(--bg-hover);
  color: var(--text-primary);
}
</style>

<style>
::highlight(chat-passage) {
  background-color: var(--bg-match);
}
</style>
