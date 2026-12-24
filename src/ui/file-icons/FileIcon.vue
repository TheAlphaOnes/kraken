<script setup lang="ts">
import { computed } from "vue";
import { Folder, FolderOpen } from "reicon-vue";
import { fileIcon } from "./file-icons";

const { name, folder } = defineProps<{ name: string; folder?: "open" | "closed" }>();

const icon = computed(() => (folder ? undefined : fileIcon(name)));
</script>

<template>
  <!-- All folders look the same, so that the files stand out. -->
  <component
    :is="folder === 'open' ? FolderOpen : Folder"
    v-if="folder"
    class="file-icon folder-icon"
    weight="Filled"
    :size="16"
    aria-hidden="true"
  />
  <!-- The markup comes from `symbols.json`, never from a file of the user. -->
  <svg
    v-else
    class="file-icon"
    :viewBox="icon?.box ?? '0 0 24 24'"
    width="16"
    height="16"
    fill="none"
    aria-hidden="true"
    v-html="icon?.body"
  />
</template>

<style scoped>
.file-icon {
  flex: none;
}

.folder-icon {
  color: var(--text-tertiary);
}
</style>
