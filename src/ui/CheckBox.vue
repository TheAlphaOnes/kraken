<script setup lang="ts">
import { Check, Minus } from "reicon-vue";

/** `some`: a part of what it stands for is chosen. */
defineOptions({ inheritAttrs: false });
const { on, some } = defineProps<{ on: boolean; some?: boolean }>();
const emit = defineEmits<{ toggle: [] }>();
</script>

<template>
  <span class="box" :class="$attrs.class">
    <!-- The parent decides what it shows. -->
    <input
      v-bind="{ ...$attrs, class: undefined }"
      type="checkbox"
      :checked="on"
      :indeterminate.prop="some && !on"
      @click.prevent="emit('toggle')"
    />
    <Check v-if="on" class="mark" :size="12" aria-hidden="true" />
    <Minus v-else-if="some" class="mark" :size="12" aria-hidden="true" />
  </span>
</template>

<style scoped>
.box {
  position: relative;
  display: inline-grid;
  flex: none;
  place-items: center;
  width: 16px;
  height: 16px;
}

input {
  width: 14px;
  height: 14px;
  margin: 0;
  border: 1px solid var(--border-strong);
  border-radius: 4px;
  appearance: none;
  transition:
    border-color var(--duration-fast) var(--ease-out),
    background-color var(--duration-fast) var(--ease-out);
}

/* The whole height of a row. */
input::after {
  content: "";
  position: absolute;
  inset: -6px;
}

input:hover {
  border-color: var(--text-secondary);
}

input:is(:checked, :indeterminate) {
  border-color: var(--accent);
  background: var(--accent);
}

.mark {
  position: absolute;
  color: var(--text-on-accent);
  pointer-events: none;
}
</style>
