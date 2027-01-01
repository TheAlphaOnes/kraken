<script setup lang="ts">
/** Stands in the place of something that an agent still writes and that shows only when it is whole. */
const { label, isChart } = defineProps<{
  label: string;
  /** Looks like the chart that comes. */
  isChart?: boolean;
}>();
const HEIGHTS = [52, 78, 61, 90, 44, 70, 84];
</script>

<template>
  <div class="pending" :class="{ chart: isChart }" role="status" :aria-label="label">
    <span class="label">{{ label }}</span>
    <span
      v-for="(height, i) in isChart ? HEIGHTS : [100]"
      :key="i"
      class="bar"
      :style="{ height: `${height}%`, animationDelay: `${i * 90}ms` }"
      data-progress
      aria-hidden="true"
    />
  </div>
</template>

<style scoped>
.pending {
  position: relative;
  display: flex;
  align-items: flex-end;
  gap: var(--space-2);
  height: 120px;
  padding-top: 32px;
  user-select: none;
  -webkit-user-select: none;
}

.chart {
  height: 200px;
}

.label {
  position: absolute;
  top: 4px;
  left: 0;
  color: var(--text-secondary);
  font-size: var(--text-small);
}

.bar {
  flex: 1;
  border-radius: var(--radius-medium);
  background: var(--bg-hover);
  animation: wait 1.4s ease-in-out infinite alternate;
}

.chart .bar {
  border-radius: 4px 4px 0 0;
}

@keyframes wait {
  to {
    opacity: 0.35;
  }
}
</style>
