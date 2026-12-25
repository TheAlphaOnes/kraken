<script setup lang="ts">
import { inject } from "vue";
import { FileText } from "reicon-vue";
import IconButton from "../../ui/IconButton.vue";
import { OPEN_LOCAL } from "../../ui/markdown/local-links";

/** Shows the file of a step in the editor. */
const { file } = defineProps<{ file: string | null }>();

const open = inject(OPEN_LOCAL, null);
</script>

<template>
  <!-- It stands in the row that a click opens. -->
  <IconButton v-if="open && file" small :icon="FileText" label="Open in the editor" @click.stop="open(file)" />
</template>
