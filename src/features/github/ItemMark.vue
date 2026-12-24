<script setup lang="ts">
import { computed } from "vue";
import { Hierarchy, CheckCircle, RecordCircle3, XCircle } from "reicon-vue";
import type { Item } from "../git/github-api";

/** Whether it is open, as an icon with a color. */
const { item } = defineProps<{ item: Pick<Item, "kind" | "state"> }>();

const icon = computed(() => {
  if (item.kind === "issue") return item.state === "open" ? RecordCircle3 : CheckCircle;
  return item.state === "merged" ? CheckCircle : item.state === "closed" ? XCircle : Hierarchy;
});
</script>

<template>
  <component :is="icon" class="mark" :class="[item.kind, item.state]" :size="16" aria-hidden="true" />
</template>

<style scoped>
.mark {
  flex: none;
  color: var(--text-tertiary);
}

.open {
  color: var(--text-success);
}

.merged,
.issue.closed {
  color: var(--accent-text);
}

.pullRequest.closed {
  color: var(--text-danger);
}
</style>
