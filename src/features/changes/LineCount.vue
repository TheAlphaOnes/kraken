<script setup lang="ts">
import type { Change } from "../project/git-api";

const { change } = defineProps<{ change: Pick<Change, "added" | "removed"> }>();
</script>

<template>
  <span class="counts">
    <span v-if="change.added" class="added" :aria-label="`${change.added} lines added`">+{{ change.added }}</span>
    <span v-if="change.removed" class="gone" :aria-label="`${change.removed} lines removed`"
      >−{{ change.removed }}</span
    >
  </span>
</template>

<style scoped>
.counts {
  display: flex;
  flex: none;
  gap: 6px;
  font-size: 12px;
  font-variant-numeric: tabular-nums;
}

.added {
  color: var(--text-success);
}

.gone {
  color: var(--text-danger);
}
</style>
