<script setup lang="ts">
import { computed } from "vue";
import { currentWork, type AgentMessage } from "./conversation";

const { message } = defineProps<{ message: AgentMessage }>();
const emit = defineEmits<{ stop: [] }>();

const work = computed(() => currentWork(message));
</script>

<template>
  <div class="status">
    <svg class="spinner" viewBox="0 0 14 14" data-progress aria-hidden="true">
      <circle class="track" cx="7" cy="7" r="5.75" />
      <circle class="arc" cx="7" cy="7" r="5.75" pathLength="100" />
    </svg>
    <span class="label" role="status">{{ work.label }}</span>
    <span v-if="work.detail" class="detail">{{ work.detail }}</span>
    <button type="button" class="stop" @click="emit('stop')">Stop</button>
  </div>
</template>

<style scoped>
.status {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  min-width: 0;
  color: var(--text-secondary);
  font-size: var(--text-small);
}

.spinner {
  flex: none;
  width: 14px;
  height: 14px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.5;
}

.track {
  opacity: 0.25;
}

.arc {
  stroke-dasharray: 28 72;
  stroke-linecap: round;
}

.label {
  flex: none;
}

.detail {
  overflow: hidden;
  color: var(--text-tertiary);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.stop {
  position: relative;
  flex: none;
  padding: 0 var(--space-1);
  border: 0;
  border-radius: var(--radius-small);
  background: none;
  color: var(--text-primary);
  font-weight: 500;
}

.stop::after {
  content: "";
  position: absolute;
  inset: -10px -6px;
}

.stop:hover {
  text-decoration: underline;
  text-underline-offset: 3px;
}

@media (prefers-reduced-motion: no-preference) {
  .spinner {
    animation: turn 1s linear infinite;
  }
}

@keyframes turn {
  to {
    transform: rotate(1turn);
  }
}
</style>
