<script setup lang="ts">
import { shallowRef } from "vue";
import ConfirmDialog from "../../ui/ConfirmDialog.vue";
import { useProjectStore } from "./project-store";

/** Gets a repository of the internet. The system asks for the folder. */
const emit = defineEmits<{ close: [] }>();

const { clone } = useProjectStore();
const address = shallowRef("");
const isCloning = shallowRef(false);
const problem = shallowRef("");

async function start() {
  if (isCloning.value || !address.value.trim()) return;
  isCloning.value = true;
  problem.value = "";
  try {
    if (await clone(address.value)) emit("close");
  } catch (reason) {
    problem.value = String(reason).replace(/^(Git|GitHub): /, "");
  } finally {
    isCloning.value = false;
  }
}
</script>

<template>
  <ConfirmDialog
    title="Clone a repository"
    :confirm-label="isCloning ? 'Cloning…' : 'Choose a folder'"
    @confirm="start"
    @cancel="emit('close')"
  >
    <input
      v-model="address"
      class="address"
      type="text"
      placeholder="owner/name or an address"
      aria-label="Repository"
      autofocus
      autocomplete="off"
      spellcheck="false"
      @keydown.enter.prevent="start"
    />
    <p v-if="problem" class="problem" role="alert">{{ problem }}</p>
  </ConfirmDialog>
</template>

<style scoped>
.address {
  width: 100%;
  height: var(--control-size);
  padding-inline: var(--space-3);
  border: 1px solid var(--border-default);
  border-radius: var(--radius-medium);
  background: var(--bg-hover);
  color: var(--text-primary);
  font: inherit;
}

.address::placeholder {
  color: var(--text-tertiary);
}

.problem {
  max-height: 160px;
  margin: var(--space-3) 0 0;
  overflow-y: auto;
  color: var(--text-danger);
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}
</style>
