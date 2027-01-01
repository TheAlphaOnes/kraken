<script setup lang="ts">
import { nodeViewProps, NodeViewWrapper } from "@tiptap/vue-3";
import { ChatRoundLine, Reply } from "reicon-vue";
import { computed, inject } from "vue";
import { mentionText, type Mention } from "../conversation";
import { GO_TO_PASSAGE } from "../passages";

const { node } = defineProps(nodeViewProps);

const goToPassage = inject(GO_TO_PASSAGE, null);
const passage = computed<Mention | null>(() => {
  const { kind, id, label, quote } = node.attrs;
  return kind === "passage" ? { kind, id, label, ...quote } : null;
});
</script>

<template>
  <NodeViewWrapper
    v-if="passage"
    as="span"
    class="chip passage"
    data-kind="passage"
    :title="passage.text"
    @click="goToPassage?.(passage)"
    ><Reply class="chip-icon" :size="13" aria-hidden="true" />{{ mentionText(passage) }}</NodeViewWrapper
  >
  <NodeViewWrapper v-else as="span" class="chip" :data-kind="node.attrs.kind"
    ><ChatRoundLine v-if="node.attrs.kind === 'chat'" class="chip-icon" :size="13" aria-hidden="true" />{{
      node.attrs.mentionSuggestionChar
    }}{{ node.attrs.label }}</NodeViewWrapper
  >
</template>

<style scoped>
.passage {
  cursor: pointer;
}

.chip-icon {
  margin-right: 3px;
  vertical-align: -2px;
}
</style>
