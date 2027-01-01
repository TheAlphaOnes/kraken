<script setup lang="ts">
import { computed } from "vue";
import { formatDuration } from "../../lib/age";
import { useClock } from "../../lib/clock";
import BrailleLoader from "./BrailleLoader.vue";
import { currentWork, type AgentMessage } from "./conversation";

const { message } = defineProps<{ message: AgentMessage }>();
const emit = defineEmits<{ stop: [] }>();

const work = computed(() => currentWork(message));

const now = useClock(() => true);
const time = computed(() => {
  const { startedAt } = message;
  return startedAt ? formatDuration(Math.max(0, Math.floor((now.value - startedAt) / 1000))) : "";
});
</script>

<template>
  <div class="status">
    <BrailleLoader :rhythm="work.rhythm" />
    <!-- A new one for each work, so that the words change softly. -->
    <span :key="work.label" class="label" role="status">{{ work.label }}</span>
    <span v-if="work.detail" class="detail">{{ work.detail }}</span>
    <span v-if="time" class="time">{{ time }}</span>
    <button type="button" class="stop" title="Stop (Esc)" @click="emit('stop')">Stop</button>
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

.label {
  flex: none;
  animation: change 160ms var(--ease-out);
}

@keyframes change {
  from {
    opacity: 0;
    transform: translateY(3px);
  }
}

.detail {
  overflow: hidden;
  color: var(--text-tertiary);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.time {
  flex: none;
  color: var(--text-tertiary);
  font-variant-numeric: tabular-nums;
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
</style>
