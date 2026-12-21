<script setup lang="ts">
import { onMounted, shallowRef, useTemplateRef, watch } from "vue";
import { ChevronDown, ChevronUp, X, Magnifier } from "reicon-vue";
import IconButton from "../../ui/IconButton.vue";
import { terminalApi, type FindResult, type FindStep } from "./api";

const { terminalId } = defineProps<{ terminalId: number }>();
const emit = defineEmits<{ close: []; error: [message: string] }>();

const query = shallowRef("");
const result = shallowRef<FindResult | null>(null);
const field = useTemplateRef<HTMLInputElement>("field");

async function find(step: FindStep) {
  const wanted = query.value;
  try {
    const found = await terminalApi.find(terminalId, wanted, step);
    // Answers to older text are of no use.
    if (wanted === query.value) result.value = wanted ? found : null;
  } catch (reason) {
    emit("error", String(reason));
  }
}

watch([query, () => terminalId], () => find("nearest"));

function focus() {
  field.value?.focus();
  field.value?.select();
}
onMounted(focus);
defineExpose({ focus });
</script>

<template>
  <form class="find" role="search" @submit.prevent @keydown.esc.stop="emit('close')">
    <Magnifier class="icon" :size="16" aria-hidden="true" />
    <input
      ref="field"
      v-model="query"
      class="field"
      type="text"
      placeholder="Find in output"
      aria-label="Find in output"
      autocomplete="off"
      spellcheck="false"
      @keydown.enter.exact.prevent="find('previous')"
      @keydown.shift.enter.prevent="find('next')"
    />
    <span class="count" role="status">
      <template v-if="result">
        {{ result.total === 0 ? "No results" : `${result.current} of ${result.total}` }}
      </template>
    </span>
    <IconButton :icon="ChevronUp" label="Previous match" shortcut="Enter" :disabled="!result?.total" @click="find('previous')" />
    <IconButton :icon="ChevronDown" label="Next match" shortcut="Shift+Enter" :disabled="!result?.total" @click="find('next')" />
    <IconButton :icon="X" label="Close find" shortcut="Esc" @click="emit('close')" />
  </form>
</template>

<style scoped>
.find {
  display: flex;
  align-items: center;
  gap: var(--space-1);
  width: min(380px, 100%);
  padding: var(--space-1) var(--space-1) var(--space-1) var(--space-3);
  border: 1px solid var(--border-default);
  border-radius: var(--radius-large);
  background: var(--bg-raised);
  box-shadow: var(--shadow-panel);
}

.icon {
  flex: none;
  color: var(--text-secondary);
}

.field {
  flex: 1;
  min-width: 0;
  height: var(--control-size);
  padding-inline: var(--space-1);
  border: 0;
  outline: none;
  background: none;
  color: inherit;
  font: inherit;
  font-size: var(--text-small);
}

.field::placeholder {
  color: var(--text-secondary);
}

.find:has(.field:focus-visible) {
  border-color: var(--border-strong);
}

.count {
  color: var(--text-secondary);
  font-size: var(--text-small);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}
</style>
