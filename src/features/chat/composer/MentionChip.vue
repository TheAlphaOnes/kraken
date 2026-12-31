<script setup lang="ts">
import { nodeViewProps, NodeViewWrapper } from "@tiptap/vue-3";
import { ChatRoundLine } from "reicon-vue";

const { node } = defineProps(nodeViewProps);
</script>

<template>
  <NodeViewWrapper as="span" class="chip" :data-kind="node.attrs.kind"
    ><ChatRoundLine v-if="node.attrs.kind === 'chat'" class="chip-icon" :size="13" aria-hidden="true" />{{
      node.attrs.mentionSuggestionChar
    }}{{ node.attrs.label }}</NodeViewWrapper
  >
</template>

<style scoped>
.chip-icon {
  margin-right: 3px;
  vertical-align: -2px;
}
</style>
