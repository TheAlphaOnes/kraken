<script setup lang="ts">
import { computed, onMounted, shallowRef, useTemplateRef } from "vue";
import { EditorView } from "@codemirror/view";

/** Takes a line, or a line and a column, such as 12:5. */
const { view } = defineProps<{ view: EditorView }>();
const emit = defineEmits<{ close: [] }>();

const { doc } = view.state;
const field = useTemplateRef<HTMLInputElement>("field");
const text = shallowRef("");
const place = computed(() => {
  const [, line, column] = /^\s*(\d+)(?:[:,](\d+))?\s*$/.exec(text.value) ?? [];
  if (!line) return null;
  const { from, to } = doc.line(Math.min(doc.lines, Math.max(1, Number(line))));
  return Math.min(to, from + Math.max(0, Number(column ?? 1) - 1));
});

function go() {
  if (place.value === null) return;
  view.dispatch({
    selection: { anchor: place.value },
    effects: EditorView.scrollIntoView(place.value, { y: "center" }),
  });
  close();
}

function close() {
  emit("close");
  view.focus();
}

onMounted(() => field.value?.focus());
</script>

<template>
  <form class="line" @submit.prevent="go" @keydown.esc.stop.prevent="close" @focusout="emit('close')">
    <input
      ref="field"
      v-model="text"
      class="field"
      type="text"
      inputmode="numeric"
      placeholder="Go to line"
      aria-label="Go to line"
      autocomplete="off"
    />
    <span class="count">of {{ doc.lines }}</span>
  </form>
</template>

<style scoped>
.line {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  height: 40px;
  padding-inline: var(--space-3);
  border-radius: var(--radius-large);
  background: var(--bg-raised);
  box-shadow: var(--shadow-overlay);
  font-size: var(--text-small);
}

.field {
  width: 100px;
  padding: 0;
  border: 0;
  outline: none;
  background: none;
  color: var(--text-primary);
  font: inherit;
}

.field::placeholder,
.count {
  color: var(--text-tertiary);
}

.count {
  font-variant-numeric: tabular-nums;
}
</style>
