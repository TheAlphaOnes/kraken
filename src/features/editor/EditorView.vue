<script setup lang="ts">
import { storeToRefs } from "pinia";
import { onBeforeUnmount, onMounted } from "vue";
import { hasMainModifier } from "../../lib/platform";
import Button from "../../ui/Button.vue";
import ConfirmDialog from "../../ui/ConfirmDialog.vue";
import WelcomeBanner from "../../ui/WelcomeBanner.vue";
import { baseName, useProjectStore } from "../project/project-store";
import EditorPane from "./EditorPane.vue";
import EditorTabs from "./EditorTabs.vue";
import { useOpenFilesStore } from "./open-files-store";

const projects = useProjectStore();
const { project } = storeToRefs(projects);
const { choose } = projects;
const openFiles = useOpenFilesStore();
const { active, error, pendingClose } = storeToRefs(openFiles);
const { save, reload, requestClose, close, storeSoon } = openFiles;

function handleShortcut(event: KeyboardEvent) {
  if (!active.value || !hasMainModifier(event) || event.shiftKey || event.altKey) return;
  if (event.code === "KeyS") void save(active.value.path);
  else if (event.code === "KeyW") requestClose(active.value.path);
  else return;
  event.preventDefault();
}

onMounted(() => window.addEventListener("keydown", handleShortcut));
onBeforeUnmount(() => window.removeEventListener("keydown", handleShortcut));
</script>

<template>
  <section class="editor" aria-label="Editor">
    <p v-if="error" class="notice problem" role="alert">{{ error }}</p>
    <div v-if="active?.issue === 'changed'" class="notice" role="alert">
      <span class="message">Another program changed this file, and you have unsaved changes.</span>
      <Button @click="reload(active.path)">Use the version on disk</Button>
      <Button @click="save(active.path, true)">Keep mine</Button>
    </div>
    <div v-else-if="active?.issue === 'missing'" class="notice" role="alert">
      <span class="message">This file is no longer on disk.</span>
      <Button @click="save(active.path)">Save it again</Button>
    </div>

    <EditorPane v-if="active" class="pane" :file="active" @change="storeSoon" />
    <div v-else class="empty">
      <WelcomeBanner />
      <Button v-if="!project" @click="choose">Open a folder</Button>
    </div>

    <div v-if="active" class="tabs-place"><EditorTabs /></div>

    <ConfirmDialog
      v-if="pendingClose"
      title="Close without saving?"
      is-danger
      confirm-label="Close without saving"
      @confirm="close(pendingClose)"
      @cancel="pendingClose = null"
    >
      Your changes to <strong>{{ baseName(pendingClose) }}</strong> will be lost.
    </ConfirmDialog>
  </section>
</template>

<style scoped>
.editor {
  position: relative;
  display: flex;
  flex-direction: column;
  height: 100%;
}

.pane {
  flex: 1;
}

/* Above the bottom bar, with the code passing below both. */
.tabs-place {
  position: absolute;
  inset: auto 0 calc(var(--bottom-bar-height) + var(--space-3) + var(--space-2));
  display: flex;
  flex-direction: column;
  align-items: center;
  padding-inline: var(--space-3);
  pointer-events: none;
}

.tabs-place > * {
  width: 100%;
  pointer-events: auto;
}

.empty {
  display: grid;
  flex: 1;
  place-content: center;
  justify-items: center;
}

.keys {
  color: var(--text-tertiary);
  font: inherit;
}

.notice {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2);
  margin: 0;
  padding: var(--space-2) var(--space-3);
  border-bottom: 1px solid var(--border-default);
  font-size: var(--text-small);
}

.message {
  flex: 1;
}

.problem {
  color: var(--text-danger);
}
</style>
