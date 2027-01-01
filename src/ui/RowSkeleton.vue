<script setup lang="ts">
/** Stands where rows of two lines will be, while they are on their way. */
const { label, rows = 5 } = defineProps<{ label: string; rows?: number }>();
const WIDTHS = [46, 62, 38, 54, 42, 58];
</script>

<template>
  <div class="skeleton" role="status" :aria-label="label">
    <div v-for="i in rows" :key="i" class="row" :style="{ animationDelay: `${i * 90}ms` }" data-progress>
      <span class="mark" />
      <span class="lines">
        <span class="bar" :style="{ width: `${WIDTHS[i % WIDTHS.length]}%` }" />
        <span class="bar small" :style="{ width: `${WIDTHS[(i + 2) % WIDTHS.length] / 2}%` }" />
      </span>
    </div>
  </div>
</template>

<style scoped>
.row {
  display: flex;
  align-items: center;
  gap: var(--space-3);
  height: 54px;
  padding-inline: var(--space-3);
  animation: wait 1.4s ease-in-out infinite alternate;
}

.mark {
  width: 16px;
  height: 16px;
  border-radius: 50%;
  background: var(--bg-selected);
}

.lines {
  display: grid;
  flex: 1;
  gap: var(--space-2);
}

.bar {
  height: 10px;
  border-radius: 5px;
  background: var(--bg-selected);
}

.small {
  height: 8px;
  background: var(--bg-hover);
}

@keyframes wait {
  to {
    opacity: 0.45;
  }
}
</style>
