<script setup lang="ts">
import { computed, nextTick, shallowRef, useTemplateRef, watch } from "vue";
import { ArrowUp, Clock, Edit, X } from "reicon-vue";
import { useClock } from "../../lib/clock";
import Button from "../../ui/Button.vue";
import IconButton from "../../ui/IconButton.vue";
import type { IdleRule } from "./chat-file";

/** On top of the message box: what the agent looks at when nothing happens in the chat. */
const { rule, runsAt } = defineProps<{ rule?: IdleRule; runsAt?: number; canRun: boolean }>();
const emit = defineEmits<{ set: [rule: IdleRule | undefined]; run: []; close: [] }>();
/** It is written, and not only shown. */
const isWriting = defineModel<boolean>("isWriting", { required: true });

const LONGEST = 24 * 60;
const text = shallowRef("");
const minutes = shallowRef<number | "">(5);
const field = useTemplateRef<HTMLInputElement>("field");
const isValid = computed(
  () =>
    text.value.trim() !== "" &&
    Number.isInteger(minutes.value) &&
    Number(minutes.value) >= 1 &&
    Number(minutes.value) <= LONGEST,
);

const now = useClock(() => runsAt !== undefined);
const wait = computed(() => {
  if (!rule) return "";
  if (runsAt === undefined) return `after ${rule.minutes} min idle`;
  const seconds = Math.max(0, Math.ceil((runsAt - now.value) / 1000));
  return `in ${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
});

function write() {
  text.value = rule?.text ?? "";
  minutes.value = rule?.minutes ?? 5;
}

function save() {
  if (!isValid.value) return;
  emit("set", { text: text.value.trim(), minutes: Number(minutes.value) });
  close();
}

function close() {
  isWriting.value = false;
  emit("close");
}

function remove() {
  emit("set", undefined);
  close();
}

// Also when the command opens it while the rule shows.
watch(
  isWriting,
  async (isOpen) => {
    if (!isOpen) return;
    write();
    await nextTick();
    field.value?.focus();
  },
  { immediate: true },
);
</script>

<template>
  <form v-if="isWriting" class="idle writing" @submit.prevent="save" @keydown.esc.stop.prevent="close">
    <Clock class="icon" :size="14" aria-hidden="true" />
    <input
      ref="field"
      v-model="text"
      class="field text"
      type="text"
      placeholder="If the feature is done, build and install"
      aria-label="What the agent does when idle, and on what condition"
      autocomplete="off"
    />
    <label class="time">
      after
      <input v-model.number="minutes" class="field minutes" type="number" min="1" :max="LONGEST" aria-label="Minutes" />
      min idle
    </label>
    <Button class="save" type="submit" :disabled="!isValid">Save</Button>
    <IconButton small :icon="X" label="Cancel" @click="close" />
  </form>
  <div v-else-if="rule" class="idle">
    <Clock class="icon" :size="14" aria-hidden="true" />
    <span class="text shown" :title="rule.text">{{ rule.text }}</span>
    <span class="time">{{ wait }}</span>
    <IconButton v-if="canRun" small :icon="ArrowUp" label="Ask the agent now" @click="emit('run')" />
    <IconButton small :icon="Edit" label="Edit" @click="isWriting = true" />
    <IconButton small :icon="X" label="Remove" @click="remove" />
  </div>
</template>

<style scoped>
.idle {
  display: flex;
  align-items: center;
  min-height: 28px;
  margin-bottom: var(--space-1);
  padding: 0 0 var(--space-1) var(--space-2);
  border-bottom: 1px solid var(--border-default);
  color: var(--text-secondary);
  font-size: var(--text-small);
}

/* In a narrow chat the time goes below the text. */
.writing {
  flex-wrap: wrap;
}

.writing .text {
  flex-basis: 160px;
}

.icon {
  flex: none;
  margin-right: var(--space-2);
  color: var(--text-tertiary);
}

.text {
  flex: 1;
  min-width: 0;
}

.shown {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.time {
  flex: none;
  margin-inline: auto var(--space-2);
  padding-left: var(--space-2);
  color: var(--text-tertiary);
  font-variant-numeric: tabular-nums;
}

.field {
  height: 24px;
  padding: 0;
  border: 0;
  outline: none;
  background: none;
  color: var(--text-primary);
  font: inherit;
}

.field::placeholder {
  color: var(--text-tertiary);
}

.minutes {
  width: 40px;
  border-radius: var(--radius-small);
  background: var(--bg-selected);
  text-align: center;
  appearance: textfield;
}

.minutes::-webkit-inner-spin-button {
  display: none;
}

.minutes:focus-visible {
  box-shadow: 0 0 0 1px var(--border-strong);
}

.save {
  height: 24px;
}
</style>
