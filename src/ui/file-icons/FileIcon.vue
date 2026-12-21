<script setup lang="ts">
import { computed } from "vue";
import { iconBody } from "./file-icons";

const { name, folder } = defineProps<{ name: string; folder?: "open" | "closed" }>();

const body = computed(() => iconBody(name, folder));
</script>

<template>
  <!-- The markup comes from the icon package, never from a file. -->
  <svg class="file-icon" :class="{ 'is-folder': folder }" viewBox="0 0 16 16" width="16" height="16" aria-hidden="true" v-html="body" />
</template>

<style scoped>
/* The pack is drawn on the pixel grid with lines of 1px. Other widths blur. */
.file-icon {
  flex: none;
  opacity: 0.85;
}

/* A soft solid shape. Outlines as bright as the names are hard to look at. */
.is-folder {
  color: var(--text-tertiary);
}

.is-folder :deep(path) {
  fill: currentColor;
  stroke: currentColor;
}

/* Sharp screens have room for a heavier line. */
@media (min-resolution: 2dppx) {
  .file-icon {
    stroke-width: 1.2;
  }
}
</style>
