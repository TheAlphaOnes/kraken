<script setup lang="ts">
import { storeToRefs } from "pinia";
import { onBeforeUnmount, onMounted, useTemplateRef, watch } from "vue";
import { EditorView } from "@codemirror/view";
import { useSettingsStore } from "../../lib/settings";
import { baseName } from "../project/project-store";
import { createState, loadLanguage, wrapLines } from "./editor-setup";
import { useOpenFilesStore, type OpenFile } from "./open-files-store";

const { file } = defineProps<{ file: OpenFile }>();
const emit = defineEmits<{ change: [] }>();

const { files } = storeToRefs(useOpenFilesStore());
const openTexts = () => files.value.map(({ doc }) => doc);

const settings = useSettingsStore();
const host = useTemplateRef<HTMLElement>("host");
let view: EditorView | null = null;

function prepare(next: OpenFile) {
  if (next.state) return next.state;
  const state = createState(next.doc, openTexts, (updated) => {
    const changed = !updated.doc.eq(next.doc);
    next.state = updated;
    next.doc = updated.doc;
    if (changed) emit("change");
  });
  next.state = state;
  loadLanguage(baseName(next.path), next.doc)
    .then((effects) => {
      if (!effects || !next.state) return;
      if (view?.state === next.state) view.dispatch({ effects });
      else next.state = next.state.update({ effects }).state;
    })
    // Code without colors can still be edited.
    .catch((reason) => console.error("Could not load the language.", reason));
  return state;
}

function show(next: OpenFile) {
  if (!view) return;
  view.setState(prepare(next));
  view.dispatch({ effects: wrapLines(settings.editorWrapsLines) });
  if (next.scroll) view.dispatch({ effects: next.scroll });
  view.focus();
}

onMounted(() => {
  if (!host.value) return;
  view = new EditorView({ parent: host.value });
  show(file);
});
onBeforeUnmount(() => {
  if (view) file.scroll = view.scrollSnapshot();
  view?.destroy();
  view = null;
});

watch(
  () => file,
  (next, previous) => {
    if (view) previous.scroll = view.scrollSnapshot();
    show(next);
  },
);
watch(
  () => settings.editorWrapsLines,
  (wraps) => view?.dispatch({ effects: wrapLines(wraps) }),
);
// The editor keeps the height of a line, so it has to look again.
watch(() => settings.editorFontSize, () => view?.requestMeasure(), { flush: "post" });
// The file changed on disk, or got another name.
watch(
  () => file.state,
  (state) => {
    if (!view || view.state === state) return;
    view.setState(prepare(file));
    view.dispatch({ effects: wrapLines(settings.editorWrapsLines) });
  },
);
</script>

<template>
  <div ref="host" class="pane" :style="{ '--editor-font-size': `${settings.editorFontSize}px` }" />
</template>

<style scoped>
.pane {
  min-height: 0;
  user-select: text;
  -webkit-user-select: text;
  cursor: text;
}
</style>
