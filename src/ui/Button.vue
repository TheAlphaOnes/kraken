<script setup lang="ts">
const { variant = "secondary" } = defineProps<{ variant?: "primary" | "secondary" | "danger" }>();
</script>

<template>
  <button type="button" class="button" :class="variant">
    <slot />
  </button>
</template>

<style scoped>
.button {
  position: relative;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: var(--space-2);
  height: var(--control-size);
  padding-inline: var(--space-3);
  border: 1px solid transparent;
  border-radius: var(--radius-medium);
  font-size: var(--text-small);
  font-weight: 500;
  white-space: nowrap;
  transition:
    background-color var(--duration-fast) var(--ease-out),
    transform var(--duration-fast) var(--ease-out);
}

.button::after {
  content: "";
  position: absolute;
  inset: calc((var(--control-size) - var(--hit-target)) / 2) 0;
}

.primary {
  background: var(--accent);
  color: var(--text-on-accent);
}

.primary:hover {
  background: var(--accent-hover);
}

.secondary {
  border-color: var(--border-default);
  background: var(--bg-hover);
}

.secondary:hover {
  background: var(--bg-selected);
}

/* A tint, so that it warns and does not shout. */
.danger {
  background: var(--bg-danger);
  color: var(--text-danger);
}

.danger:hover {
  background: var(--bg-danger-hover);
}

.button:active {
  transform: scale(0.96);
}

.button:disabled {
  opacity: 0.4;
  pointer-events: none;
}
</style>
