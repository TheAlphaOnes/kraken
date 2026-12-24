<script setup lang="ts">
import { computed, onMounted, shallowRef, useTemplateRef } from "vue";

const { text = "" } = defineProps<{ text?: string }>();
/** Saving no words removes the comment. */
const emit = defineEmits<{ save: [text: string]; cancel: [] }>();

const field = useTemplateRef<HTMLTextAreaElement>("field");
const written = shallowRef(text);
const rows = computed(() => written.value.split("\n").length);
let isDone = false;

function finish(isSaved: boolean) {
  if (isDone) return;
  isDone = true;
  if (isSaved) emit("save", written.value.trim());
  else emit("cancel");
}

function handleKey(event: KeyboardEvent) {
  event.stopPropagation(); // The lines have their own use for the keys.
  if (event.isComposing) return;
  if (event.key === "Escape") finish(false);
  else if (event.key === "Enter" && !event.shiftKey) finish(true);
  else return;
  event.preventDefault();
}

/** A click elsewhere keeps the words. Another app in front changes nothing. */
function handleBlur() {
  if (document.activeElement !== field.value) finish(true);
}

onMounted(() => field.value?.focus());
</script>

<template>
  <div class="box">
    <textarea
      ref="field"
      v-model="written"
      class="field"
      :rows="rows"
      placeholder="What should change here?"
      aria-label="Comment"
      @keydown="handleKey"
      @blur="handleBlur"
    />
    <span class="keys" aria-hidden="true">↵ Save · esc Cancel</span>
  </div>
</template>

<style scoped>
.box {
  display: flex;
  align-items: end;
  gap: var(--space-3);
  padding: var(--space-2) var(--space-3);
  border-radius: var(--radius-medium);
  background: var(--bg-raised);
}

.field {
  flex: 1;
  min-width: 0;
  padding: 0;
  border: 0;
  outline: none;
  background: none;
  color: var(--text-primary);
  font: 13px/20px var(--font-ui);
  resize: none;
}

.field::placeholder,
.keys {
  color: var(--text-tertiary);
}

.keys {
  font: 12px/20px var(--font-ui);
}
</style>
