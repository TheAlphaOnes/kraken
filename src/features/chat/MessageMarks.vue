<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, shallowRef, useTemplateRef, watch } from "vue";
import { isMac } from "../../lib/platform";
import { messageText, replyText, type Message } from "./conversation";

/** A short line for each message of the user, at the edge of the chat. */
const { messages, start, scroller, content } = defineProps<{
  messages: readonly Message[];
  /** The place of the first message that is in the page. */
  start: number;
  scroller: HTMLElement | null;
  content: HTMLElement | null;
}>();
const emit = defineEmits<{ go: [index: number] }>();

/** Fewer need no map. */
const FEWEST = 2;
/** More than the card shows. */
const LONGEST = 300;

const KEYS = isMac ? "⌥↑ and ⌥↓" : "Alt+Up and Alt+Down";

const marks = computed(() => messages.flatMap((message, index) => (message.role === "user" ? [index] : [])));
const list = useTemplateRef<HTMLElement>("list");

/** The mark of the message that the user reads. */
const current = shallowRef(0);
/** The mark under the pointer or with the focus. */
const looked = shallowRef<number | null>(null);
const cardTop = shallowRef(0);

/** Only the words, because the card has no room for more. */
const plain = (text: string) =>
  text
    .slice(0, LONGEST)
    .replace(/^\s*(#+|>|[-*]|```\w*)\s*/gm, "")
    .replace(/[*`]/g, "")
    .trim();

const card = computed(() => {
  const index = looked.value === null ? undefined : marks.value[looked.value];
  const message = index === undefined ? undefined : messages[index];
  if (index === undefined || message?.role !== "user") return null;
  const reply = messages[index + 1];
  return { question: nameOf(index), reply: reply?.role === "agent" ? plain(replyText(reply)) : "" };
});

function nameOf(index: number): string {
  const message = messages[index];
  if (message?.role !== "user") return "";
  return messageText(message).slice(0, LONGEST).trim() || message.attachments.map(({ name }) => name).join(", ");
}

function look(mark: number, event: Event) {
  const button = event.currentTarget as HTMLElement;
  cardTop.value = button.offsetTop - (list.value?.scrollTop ?? 0) + button.offsetHeight / 2;
  looked.value = mark;
}

/** The last message that begins above the middle of what is seen. */
function findCurrent() {
  frame = 0;
  if (!scroller || !content) return;
  const middle = scroller.getBoundingClientRect().top + scroller.clientHeight / 2;
  let mark = marks.value.length - 1;
  while (mark > 0) {
    const element = content.children[marks.value[mark] - start];
    if (!element || element.getBoundingClientRect().top <= middle) break;
    mark--;
  }
  current.value = mark;
}

let frame = 0;
const findSoon = () => (frame ||= requestAnimationFrame(findCurrent));
watch(
  () => scroller,
  (element, before) => {
    before?.removeEventListener("scroll", findSoon);
    element?.addEventListener("scroll", findSoon, { passive: true });
  },
  { immediate: true },
);
watch([marks, () => content], findSoon, { immediate: true });
watch(current, async (mark) => {
  await nextTick();
  if (looked.value === null) list.value?.children[mark]?.scrollIntoView({ block: "nearest" });
});
onBeforeUnmount(() => {
  scroller?.removeEventListener("scroll", findSoon);
  cancelAnimationFrame(frame);
});

function closeCard(event: KeyboardEvent) {
  if (looked.value === null) return;
  event.preventDefault();
  looked.value = null;
}

function move(by: number) {
  const next = Math.min(marks.value.length - 1, Math.max(0, (looked.value ?? current.value) + by));
  (list.value?.children[next] as HTMLElement | undefined)?.focus();
}
</script>

<template>
  <nav
    v-if="marks.length >= FEWEST"
    class="marks"
    aria-label="Your messages"
    aria-keyshortcuts="Alt+ArrowUp Alt+ArrowDown"
    :title="`Go between your messages with ${KEYS}`"
    @pointerleave="looked = null"
  >
    <div
      ref="list"
      class="list"
      :class="{ open: looked !== null }"
      @scroll.passive="looked = null"
      @focusout="looked = null"
      @keydown.up.prevent="move(-1)"
      @keydown.down.prevent="move(1)"
      @keydown.esc="closeCard"
    >
      <button
        v-for="(index, mark) in marks"
        :key="messages[index].id"
        type="button"
        class="mark"
        :class="{
          looked: mark === looked,
          near: looked !== null && Math.abs(mark - looked) === 1,
          close: looked !== null && Math.abs(mark - looked) === 2,
        }"
        :aria-label="nameOf(index)"
        :aria-current="mark === current || undefined"
        :tabindex="mark === (looked ?? current) ? 0 : -1"
        @pointerenter="look(mark, $event)"
        @focus="look(mark, $event)"
        @click="emit('go', index)"
      />
    </div>
    <div v-if="card" class="card" :style="{ top: `${cardTop}px` }" aria-hidden="true">
      <p class="question">{{ card.question }}</p>
      <p v-if="card.reply" class="reply">{{ card.reply }}</p>
    </div>
  </nav>
</template>

<style scoped>
.marks {
  position: absolute;
  top: 45%;
  left: 0;
  z-index: 1;
  transform: translateY(-50%);
}

/* The marks are as wide as the space beside the messages, and grow over them. */
.list {
  position: relative;
  max-height: 40vh;
  overflow: hidden auto;
  scrollbar-width: none;
}

.list::-webkit-scrollbar {
  display: none;
}

.mark {
  display: flex;
  align-items: center;
  width: var(--space-4);
  height: 10px;
  padding: 0 0 0 var(--space-1);
  border: 0;
  outline: none;
  background: none;
}

.open .mark {
  width: 32px;
}

.mark::before {
  width: 24px;
  height: 2px;
  border-radius: 1px;
  background: var(--text-tertiary);
  content: "";
  opacity: 0.5;
  transform: scaleX(0.34);
  transform-origin: left;
  transition:
    transform var(--duration-fast) var(--ease-out),
    opacity var(--duration-fast) var(--ease-out);
}

.mark[aria-current]::before {
  background: var(--text-primary);
  opacity: 0.8;
}

.close::before {
  transform: scaleX(0.45);
}

.near::before {
  opacity: 0.8;
  transform: scaleX(0.66);
}

.looked::before {
  background: var(--text-primary);
  opacity: 1;
  transform: none;
}

.card {
  position: absolute;
  left: 36px;
  width: max-content;
  max-width: 320px;
  padding: var(--space-3);
  border-radius: var(--radius-large);
  background: var(--bg-raised);
  box-shadow: var(--shadow-overlay);
  font-size: var(--text-small);
  line-height: 1.45;
  pointer-events: none;
  transform: translateY(-50%);
  animation: appear var(--duration-fast) var(--ease-out);
}

.question,
.reply {
  display: -webkit-box;
  margin: 0;
  overflow: hidden;
  overflow-wrap: anywhere;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
}

.reply {
  margin-top: var(--space-1);
  color: var(--text-secondary);
}

@keyframes appear {
  from {
    opacity: 0;
  }
}
</style>
