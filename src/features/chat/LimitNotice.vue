<script setup lang="ts">
import { computed } from "vue";
import { TriangleWarning } from "reicon-vue";
import { resetText } from "./agents/limits-store";
import type { LimitWindow } from "./conversation";

/** Said before the agent stops in the middle of the work. It gets louder as less is left. */
const { agent, window } = defineProps<{ agent: string; window: LimitWindow }>();
const emit = defineEmits<{ openUsage: [] }>();

/** So little is left that the next reply can be cut off. */
const ALMOST_USED = 97;

/** Some agents tell only the amount. */
const isReached = computed(() => window.isReached || window.used >= 100);
const level = computed(() => (isReached.value ? "reached" : window.used >= ALMOST_USED ? "almost" : "near"));
const used = computed(() => (isReached.value ? 100 : Math.min(99, Math.floor(window.used))));
</script>

<template>
  <div class="limit" :class="level" role="status">
    <TriangleWarning class="icon" :size="16" aria-hidden="true" />
    <p class="text">
      <strong class="lead">{{ isReached ? "Limit reached" : `${100 - used}% left` }}</strong>
      <span class="about">{{ agent }}, {{ window.name }}</span>
    </p>
    <span class="reset">{{ resetText(window) }}</span>
    <button type="button" class="usage" @click="emit('openUsage')">Show usage</button>
    <span class="meter" :style="{ width: `${used}%` }" aria-hidden="true" />
  </div>
</template>

<style scoped>
.limit {
  --tone: var(--text-warning);
  position: relative;
  display: flex;
  align-items: center;
  gap: var(--space-2);
  min-height: 36px;
  margin-bottom: var(--space-2);
  padding: var(--space-1) var(--space-3);
  overflow: hidden;
  border-radius: var(--radius-medium);
  background: color-mix(in srgb, var(--tone) 9%, transparent);
  color: var(--text-secondary);
  font-size: var(--text-small);
}

.almost {
  --tone: var(--text-danger);
  background: color-mix(in srgb, var(--tone) 16%, transparent);
}

.reached {
  --tone: var(--text-on-danger);
  background: var(--bg-danger);
  color: var(--text-on-danger);
}

.icon {
  flex: none;
  color: var(--tone);
}

.text {
  display: flex;
  flex: 1;
  gap: var(--space-2);
  min-width: 0;
  margin: 0;
  white-space: nowrap;
}

.lead {
  color: var(--tone);
  font-weight: 600;
  font-variant-numeric: tabular-nums;
}

.about {
  overflow: hidden;
  text-overflow: ellipsis;
}

.reset {
  flex: none;
  font-size: 12px;
  font-variant-numeric: tabular-nums;
}

.usage {
  flex: none;
  padding: 0;
  border: 0;
  border-radius: var(--radius-small);
  background: none;
  color: inherit;
  font: inherit;
  font-size: 12px;
  font-weight: 600;
}

.usage:hover {
  color: var(--tone);
}

.reached .usage:hover {
  text-decoration: underline;
}

/* How much is used, along the lower edge. */
.meter {
  position: absolute;
  bottom: 0;
  left: 0;
  height: 2px;
  background: var(--tone);
}

.reached .meter {
  display: none;
}
</style>
