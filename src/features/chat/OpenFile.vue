<script setup lang="ts">
import { inject } from "vue";
import FileIcon from "../../ui/file-icons/FileIcon.vue";
import IconButton from "../../ui/IconButton.vue";
import { OPEN_LOCAL } from "../../ui/markdown/local-links";
import { baseName } from "../project/project-store";

/** Shows the file of a step in the editor. */
const { file } = defineProps<{ file: string | null }>();

const open = inject(OPEN_LOCAL, null);
</script>

<template>
  <!-- It stands in the row that a click opens. -->
  <IconButton v-if="open && file" small label="Open in the editor" @click.stop="open(file)">
    <FileIcon :name="baseName(file)" />
  </IconButton>
</template>
