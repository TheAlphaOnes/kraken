<script setup lang="ts" generic="T extends string">
import { useId } from "vue";

const { options, label } = defineProps<{
  options: readonly { value: T; label: string }[];
  label: string;
}>();

defineSlots<{ option?: (option: { value: T; label: string }) => unknown }>();

const chosen = defineModel<T>({ required: true });
const name = useId();
</script>

<template>
  <fieldset class="group" :aria-label="label">
    <label v-for="option in options" :key="option.value" class="option">
      <input
        v-model="chosen"
        class="input"
        type="radio"
        :name="name"
        :value="option.value"
        :aria-label="option.label"
      />
      <slot name="option" v-bind="option">
        <span>{{ option.label }}</span>
      </slot>
    </label>
  </fieldset>
</template>

<style scoped>
.group {
  display: flex;
  gap: 2px;
  min-width: 0;
  margin: 0;
  padding: 2px;
  border: 0;
  border-radius: var(--radius-medium);
  background: var(--bg-hover);
}

.option {
  position: relative;
  display: flex;
  align-items: center;
  height: 24px;
  padding-inline: var(--space-3);
  border-radius: calc(var(--radius-medium) - 2px);
  color: var(--text-secondary);
  font-size: var(--text-small);
  white-space: nowrap;
  transition:
    color var(--duration-fast) var(--ease-out),
    background-color var(--duration-fast) var(--ease-out);
}

.option:hover {
  color: var(--text-primary);
}

.option:has(:checked) {
  background: var(--bg-selected);
  color: var(--text-primary);
}

.option:has(:focus-visible) {
  outline: 2px solid var(--focus-ring);
}

.input {
  position: absolute;
  inset: -6px 0;
  margin: 0;
  opacity: 0;
}
</style>
