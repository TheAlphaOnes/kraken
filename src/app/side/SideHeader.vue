<script setup lang="ts">
import { Maximize, Menu } from "reicon-vue";
import IconButton from "../../ui/IconButton.vue";

/** Above the one thing that an app shows, such as a file. */
const { title, back } = defineProps<{
  title: string;
  /** The list it came from. */ back?: string;
  detail?: string;
  note?: string;
}>();
const emit = defineEmits<{ back: []; enlarge: [] }>();
</script>

<template>
  <!-- The top row of the sidebar, so it also moves the window. -->
  <header class="header" :class="{ first: !back }" data-tauri-drag-region>
    <IconButton v-if="back" small :icon="Menu" :label="back" @click="emit('back')" />
    <h2 class="title" :title="detail ?? title">{{ title }}</h2>
    <span v-if="note" class="note">{{ note }}</span>
    <IconButton small :icon="Maximize" label="Move to the center" @click="emit('enlarge')" />
  </header>
</template>

<style scoped>
.header {
  display: flex;
  flex: none;
  align-items: center;
  gap: var(--space-1);
  height: var(--header-height);
  padding-inline: var(--space-2);
  font-size: var(--text-small);
}

.first {
  padding-left: var(--space-4);
}

.title {
  flex: 1;
  min-width: 0;
  margin: 0;
  overflow: hidden;
  font-size: inherit;
  font-weight: 600;
  text-overflow: ellipsis;
  white-space: nowrap;
  pointer-events: none;
}

.note {
  flex: none;
  color: var(--text-tertiary);
}
</style>
