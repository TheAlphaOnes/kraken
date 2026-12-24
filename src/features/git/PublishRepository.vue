<script setup lang="ts">
import { computed, shallowRef } from "vue";
import ChoiceGroup from "../../ui/ChoiceGroup.vue";
import ConfirmDialog from "../../ui/ConfirmDialog.vue";
import { baseName, useProjectStore } from "../project/project-store";
import { usePublishStore } from "./publish-store";

/** Makes a repository on GitHub from the one on this computer. */
const emit = defineEmits<{ close: [] }>();

const publish = usePublishStore();
const name = shallowRef(baseName(useProjectStore().openPath ?? "").replace(/[^A-Za-z0-9._-]+/g, "-"));
const who = shallowRef<"private" | "public">("private");
const problem = shallowRef("");
const isWorking = computed(() => publish.work.doing !== null);

const WHO = [
  { value: "private", label: "Only you" },
  { value: "public", label: "Everybody" },
] as const;

async function make() {
  if (isWorking.value) return;
  if (await publish.publishRepository(name.value.trim(), who.value === "private")) emit("close");
  else problem.value = publish.work.problem;
}
</script>

<template>
  <ConfirmDialog
    title="Publish on GitHub"
    :confirm-label="isWorking ? 'Publishing…' : who === 'private' ? 'Publish' : 'Publish for everybody'"
    @confirm="make"
    @cancel="emit('close')"
  >
    <div class="form">
      <p class="text">Makes a repository there and pushes the open branch with all of its commits.</p>
      <input
        v-model="name"
        class="field"
        type="text"
        placeholder="name, or owner/name"
        aria-label="Name of the repository"
        autocomplete="off"
        spellcheck="false"
        @keydown.enter.prevent="make"
      />
      <div class="row">
        <span>Who can see it</span>
        <ChoiceGroup v-model="who" :options="WHO" label="Who can see it" />
      </div>
      <p v-if="problem" class="problem" role="alert">{{ problem }}</p>
    </div>
  </ConfirmDialog>
</template>

<style scoped src="./dialog-form.css"></style>
