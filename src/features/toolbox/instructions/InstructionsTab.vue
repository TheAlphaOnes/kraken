<script setup lang="ts">
import { nextTick, shallowRef, useTemplateRef, watch } from "vue";
import ConfirmDialog from "../../../ui/ConfirmDialog.vue";
import { useProjectStore } from "../../project/project-store";
import InstructionsList from "./InstructionsList.vue";
import InstructionsPage from "./InstructionsPage.vue";
import { useInstructionsStore, type FileName, type Template } from "./instructions-store";

/** What every agent reads first in a project. A page of one text takes the place of the list. */
const projects = useProjectStore();
const instructions = useInstructionsStore();
const list = useTemplateRef("list");
const shown = shallowRef<FileName | Template | null>(null);

async function goBack() {
  shown.value = null;
  await nextTick(); // A hidden field cannot take the focus.
  list.value?.focus();
}

function replace() {
  const answer = instructions.replacing;
  instructions.replacing = null;
  if (answer) void instructions.use(answer.template, true);
}

// Also what an agent or another program writes.
watch([() => projects.openPath, () => projects.revision], instructions.load, { immediate: true });
watch(
  () => projects.openPath,
  () => typeof shown.value === "string" && goBack(),
);
</script>

<template>
  <div>
    <InstructionsList v-show="!shown" ref="list" @show="shown = $event" />
    <InstructionsPage
      v-if="shown"
      :key="typeof shown === 'string' ? shown : shown.id"
      :shown="shown"
      @close="goBack"
      @show="shown = $event"
    />
    <ConfirmDialog
      v-if="instructions.replacing"
      title="Replace the instructions of this project?"
      confirm-label="Replace"
      @confirm="replace"
      @cancel="instructions.replacing = null"
    >
      <strong>{{ instructions.replacing.template.name || "Untitled template" }}</strong> takes the place of
      {{ instructions.replacing.names.join(" and ") }}. What was there goes to the trash.
    </ConfirmDialog>
  </div>
</template>
