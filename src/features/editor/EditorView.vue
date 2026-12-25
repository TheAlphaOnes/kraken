<script setup lang="ts">
import { storeToRefs } from "pinia";
import { computed, nextTick, onBeforeUnmount, onMounted, useTemplateRef, watch } from "vue";
import { hasMainModifier, isMac } from "../../lib/platform";
import { useSettingsStore } from "../../lib/settings";
import { hasKeys } from "../../ui/beside";
import Button from "../../ui/Button.vue";
import ConfirmDialog from "../../ui/ConfirmDialog.vue";
import WelcomeBanner from "../../ui/WelcomeBanner.vue";
import { baseName } from "../project/project-store";
import EditorPane from "./EditorPane.vue";
import EditorTabs from "./EditorTabs.vue";
import { isMarkdown } from "./language-of";
import MarkdownPage from "./MarkdownPage.vue";
import { isDrawnText, mediaKind } from "./media-kind";
import MediaPage from "./MediaPage.vue";
import { useOpenFilesStore } from "./open-files-store";

/** With a path, it shows only that file, in the right sidebar. */
const { only } = defineProps<{ only?: string }>();

const openFiles = useOpenFilesStore();
const active = computed(() => (only ? openFiles.fileOf(only) : openFiles.active));
const { error, pendingClose, target } = storeToRefs(openFiles);
const { save, reload, requestClose, close, storeSoon } = openFiles;

const settings = useSettingsStore();
const root = useTemplateRef<HTMLElement>("root");
const pane = useTemplateRef<InstanceType<typeof EditorPane>>("pane");
const isMedia = computed(() => active.value !== undefined && mediaKind(active.value.path) !== null);
const hasPage = computed(
  () => active.value !== undefined && (isMarkdown(active.value.path) || isDrawnText(active.value.path)),
);
const isPage = computed(() => hasPage.value && settings.editorRendersMarkdown);

// A place in a file is a place in its text.
watch(
  target,
  (place) => {
    if (place?.path === active.value?.path && place && (isMarkdown(place.path) || isDrawnText(place.path))) settings.editorRendersMarkdown = false;
  },
  { immediate: true },
);

/** These work on the text, so a page changes to it. */
async function inText(action: (pane: InstanceType<typeof EditorPane>) => unknown) {
  if (isPage.value) settings.editorRendersMarkdown = false;
  await nextTick();
  if (pane.value) action(pane.value);
}

function handleShortcut(event: KeyboardEvent) {
  if (!active.value || !hasKeys(root.value, event)) return;
  const { path } = active.value;
  const { code, altKey, shiftKey } = event;
  const main = hasMainModifier(event);
  const isPlain = main && !altKey && !shiftKey;
  if (isPlain && code === "KeyS") void save(path);
  else if (isPlain && code === "KeyW") only ? openFiles.closeAside(path) : requestClose(path);
  else if (isPlain && code === "KeyF") void inText((pane) => pane.openFind());
  else if (isMac ? main && altKey && !shiftKey && code === "KeyF" : isPlain && code === "KeyH")
    void inText((pane) => pane.openFind(true));
  else if (event.ctrlKey && !event.metaKey && !altKey && !shiftKey && code === "KeyG")
    void inText((pane) => pane.goToLine());
  else if (altKey && !main && !shiftKey && code === "KeyZ") settings.editorWrapsLines = !settings.editorWrapsLines;
  else if (main && shiftKey && !altKey && code === "KeyV" && hasPage.value)
    settings.editorRendersMarkdown = !settings.editorRendersMarkdown;
  else return;
  event.preventDefault();
  // The editor has some of these keys too.
  event.stopPropagation();
}

defineExpose({ selectedText: () => pane.value?.selectedText() ?? "" });

onMounted(() => window.addEventListener("keydown", handleShortcut, { capture: true }));
onBeforeUnmount(() => window.removeEventListener("keydown", handleShortcut, { capture: true }));
</script>

<template>
  <section ref="root" class="editor" aria-label="Editor">
    <p v-if="error" class="notice problem" role="alert">{{ error }}</p>
    <div v-if="active?.issue === 'changed'" class="notice" role="alert">
      <span class="message">Another program changed this file, and you have unsaved changes.</span>
      <Button @click="reload(active.path)">Use the version on disk</Button>
      <Button @click="save(active.path, true)">Keep mine</Button>
    </div>
    <div v-else-if="active?.issue === 'missing'" class="notice" role="alert">
      <span class="message">This file is no longer on disk.</span>
      <Button v-if="!isMedia" @click="save(active.path)">Save it again</Button>
    </div>

    <MediaPage
      v-if="active && (isMedia || (isPage && isDrawnText(active.path)))"
      :key="active.path"
      class="pane"
      :file="active"
    />
    <MarkdownPage v-else-if="active && isPage" class="pane" :file="active" />
    <EditorPane v-else-if="active" ref="pane" class="pane" :file="active" @change="storeSoon" />
    <div v-else class="empty">
      <WelcomeBanner />
    </div>

    <div v-if="active && !only" class="tabs-place"><EditorTabs :has-page="hasPage" /></div>

    <ConfirmDialog
      v-if="pendingClose && !only"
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
