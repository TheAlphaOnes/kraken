<script setup lang="ts">
import { shallowRef } from "vue";
import { ChevronRight, type IconComponent } from "reicon-vue";

const {
  icon,
  isRunning = false,
  hasFailed = false,
  hasDetails = true,
} = defineProps<{
  icon: IconComponent;
  isRunning?: boolean;
  hasFailed?: boolean;
  hasDetails?: boolean;
}>();

/** A long chat has thousands of these, so what is inside is made when it is first opened. */
const wasOpened = shallowRef(false);
</script>

<template>
  <component :is="hasDetails ? 'details' : 'div'" class="step" :class="{ running: isRunning, failed: hasFailed }">
    <component :is="hasDetails ? 'summary' : 'div'" class="summary" @click="wasOpened = true">
      <component :is="icon" class="icon" :size="16" aria-hidden="true" />
      <span class="label" data-progress><slot name="label" /></span>
      <ChevronRight v-if="hasDetails" class="chevron" :size="14" aria-hidden="true" />
      <span v-if="$slots.action" class="action"><slot name="action" /></span>
    </component>
    <div v-if="hasDetails && wasOpened" class="details"><slot /></div>
  </component>
</template>

<style scoped>
.step {
  min-width: 0;
  color: var(--text-secondary);
  font-size: var(--text-small);
}

.summary {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  width: fit-content;
  max-width: 100%;
  min-height: 28px;
  border-radius: var(--radius-small);
  list-style: none;
  transition: color var(--duration-fast) var(--ease-out);
}

.summary::-webkit-details-marker {
  display: none;
}

details > .summary:hover {
  color: var(--text-primary);
}

.icon,
.chevron {
  flex: none;
}

.chevron {
  opacity: 0.6;
  transition: transform var(--duration-fast) var(--ease-out);
}

.step[open] > .summary .chevron {
  transform: rotate(90deg);
}

.label {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.action {
  flex: none;
  opacity: 0;
}

.summary:is(:hover, :focus-within) > .action {
  opacity: 1;
}

.failed .icon {
  color: var(--text-danger);
}

.details {
  max-height: 320px;
  margin: var(--space-1) 0 var(--space-2) var(--space-6);
  overflow-y: auto;
}

@media (prefers-reduced-motion: no-preference) {
  .running .label {
    animation: pulse 1.6s ease-in-out infinite alternate;
  }
}

@keyframes pulse {
  to {
    opacity: 0.5;
  }
}
</style>
