<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, shallowRef, useTemplateRef, watch } from "vue";
import { ChevronDown, ChevronUp, X } from "reicon-vue";
import IconButton from "../../ui/IconButton.vue";

/** Finds words in the messages. The page marks them itself, so the messages do not change. */
const { content } = defineProps<{ content: HTMLElement | null }>();
const emit = defineEmits<{ close: []; go: [scroll: () => void] }>();

/** Marking more would make a long chat slow. */
const MOST = 1000;
const ALL = "chat-find";
const CURRENT = "chat-find-current";

const field = useTemplateRef<HTMLInputElement>("field");
const query = shallowRef("");
const matches = shallowRef<Range[]>([]);
const current = shallowRef(0);

const count = computed(() => {
  if (!query.value) return "";
  if (matches.value.length === 0) return "No results";
  return `${current.value + 1} of ${matches.value.length}${matches.value.length === MOST ? "+" : ""}`;
});

/** Colored code splits its words, so the text of all nodes is searched as one. */
function find(): Range[] {
  const text = query.value.toLowerCase();
  if (!content || !text) return [];
  const walker = document.createTreeWalker(content, NodeFilter.SHOW_TEXT);
  const nodes: { node: Text; start: number }[] = [];
  let all = "";
  while (walker.nextNode()) {
    const node = walker.currentNode as Text;
    nodes.push({ node, start: all.length });
    // A few letters get longer in lower case. They would move every place after them.
    const lower = node.data.toLowerCase();
    all += lower.length === node.data.length ? lower : node.data;
  }
  const found: Range[] = [];
  let i = 0;
  for (let at = all.indexOf(text); at >= 0 && found.length < MOST; at = all.indexOf(text, at + text.length)) {
    const end = at + text.length;
    while (nodes[i + 1]?.start <= at) i++;
    let last = i;
    while (nodes[last + 1]?.start < end) last++;
    const range = new Range();
    range.setStart(nodes[i].node, at - nodes[i].start);
    range.setEnd(nodes[last].node, end - nodes[last].start);
    // What is folded has no place on the screen.
    if (range.getClientRects().length > 0) found.push(range);
  }
  return found;
}

function mark(goes = true) {
  const range = matches.value[current.value];
  CSS.highlights?.set(ALL, new Highlight(...matches.value));
  CSS.highlights?.set(CURRENT, new Highlight(...(range ? [range] : [])));
  if (range && goes) emit("go", () => range.startContainer.parentElement?.scrollIntoView({ block: "center" }));
}

// The last match is the one closest to what the user reads.
watch(query, () => {
  matches.value = find();
  current.value = Math.max(0, matches.value.length - 1);
  mark();
});

function step(by: number) {
  matches.value = find(); // An agent can write meanwhile.
  const { length } = matches.value;
  if (length > 0) current.value = (current.value + by + length) % length;
  mark();
}

/** Code gets its colors late, in new elements. The words that were marked in the old ones are gone then. */
const observer = new MutationObserver(() => {
  if (!matches.value.some(({ collapsed }) => collapsed)) return;
  const isLost = matches.value[current.value]?.collapsed;
  matches.value = find();
  current.value = Math.max(0, Math.min(current.value, matches.value.length - 1));
  mark(isLost);
});

/** With a text, looks for that. */
function focus(text?: string) {
  if (text) query.value = text;
  field.value?.focus();
  field.value?.select();
}
onMounted(() => {
  if (content) observer.observe(content, { childList: true, subtree: true });
  focus();
});
onBeforeUnmount(() => {
  observer.disconnect();
  CSS.highlights?.delete(ALL);
  CSS.highlights?.delete(CURRENT);
});
defineExpose({ focus });
</script>

<template>
  <form class="find" role="search" @submit.prevent @keydown.esc.stop.prevent="emit('close')">
    <input
      ref="field"
      v-model="query"
      class="field"
      type="text"
      placeholder="Find in this chat"
      aria-label="Find in this chat"
      autocomplete="off"
      autocapitalize="off"
      spellcheck="false"
      @keydown.enter.exact.prevent="step(-1)"
      @keydown.shift.enter.prevent="step(1)"
    />
    <span class="count" role="status">{{ count }}</span>
    <IconButton
      small
      :icon="ChevronUp"
      label="Earlier match"
      shortcut="Enter"
      :disabled="matches.length === 0"
      @click="step(-1)"
    />
    <IconButton
      small
      :icon="ChevronDown"
      label="Later match"
      shortcut="Shift+Enter"
      :disabled="matches.length === 0"
      @click="step(1)"
    />
    <IconButton small :icon="X" label="Close" shortcut="Esc" @click="emit('close')" />
  </form>
</template>

<style scoped>
.find {
  display: flex;
  align-items: center;
  gap: 2px;
  padding: 6px;
  border-radius: var(--radius-large);
  background: var(--bg-raised);
  box-shadow: var(--shadow-overlay);
  font-size: var(--text-small);
}

.field {
  width: 200px;
  height: 28px;
  padding: 0 var(--space-2);
  border: 0;
  border-radius: var(--radius-small);
  outline: none;
  background: var(--bg-hover);
  color: var(--text-primary);
  font: inherit;
}

.field:focus {
  background: var(--bg-selected);
}

.field::placeholder {
  color: var(--text-tertiary);
}

/* A fixed place, so that the buttons do not move with the number. */
.count {
  min-width: 72px;
  padding-inline: var(--space-2);
  color: var(--text-secondary);
  font-size: 12px;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}
</style>

<style>
::highlight(chat-find) {
  background-color: var(--bg-match);
}

::highlight(chat-find-current) {
  background-color: var(--accent);
  color: var(--text-on-accent);
}
</style>
