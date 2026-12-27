<script setup lang="ts">
import type { IconComponent } from "reicon-vue";

const {
  icon,
  label,
  shortcut,
  selected = false,
  small = false,
} = defineProps<{
  /** A slot can stand in its place, for an icon that is not from reicon. */
  icon?: IconComponent;
  label: string;
  shortcut?: string;
  /** Brightens the icon. The parent draws the highlight behind it. */
  selected?: boolean;
  small?: boolean;
}>();
</script>

<template>
  <button
    type="button"
    class="icon-button"
    :class="{ selected, small }"
    :aria-label="label"
    :title="shortcut ? `${label} (${shortcut})` : label"
  >
    <slot>
      <component v-if="icon" :is="icon" :size="small ? 14 : 18" aria-hidden="true" />
    </slot>
  </button>
</template>

<style scoped>
.icon-button {
  position: relative;
  display: grid;
  place-items: center;
  width: var(--control-size);
  height: var(--control-size);
  padding: 0;
  border: 0;
  border-radius: var(--radius-medium);
  background: transparent;
  color: var(--text-secondary);
  transition:
    color var(--duration-fast) var(--ease-out),
    background-color var(--duration-fast) var(--ease-out),
    transform var(--duration-fast) var(--ease-out);
}

.icon-button::after {
  content: "";
  position: absolute;
  inset: calc((var(--control-size) - var(--hit-target)) / 2);
}

.icon-button:is(:hover, :focus-visible) {
  background: var(--bg-hover);
  color: var(--text-primary);
}

/* A fill, as in every list, and not a frame. */
.icon-button:focus-visible {
  outline: none;
  background: var(--bg-selected);
}

.icon-button.selected:not(:focus-visible) {
  background: transparent;
  color: var(--text-primary);
}

.icon-button:active {
  transform: scale(0.96);
}

.icon-button:disabled {
  opacity: 0.4;
  pointer-events: none;
}

/* For rows of content, where a full-size button would stand out. */
.small {
  --control-size: 24px;
  --hit-target: 28px;
}
</style>
