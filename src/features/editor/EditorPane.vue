<script setup lang="ts">
import { storeToRefs } from "pinia";
import { nextTick, onBeforeUnmount, onMounted, shallowRef, useTemplateRef, watch } from "vue";
import { openSearchPanel, searchPanelOpen } from "@codemirror/search";
import type { EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { useSettingsStore } from "../../lib/settings";
import { leavesFocus } from "../../ui/beside";
import { baseName } from "../project/project-store";
import { createState, loadLanguage, wrapLines } from "./editor-setup";
import FindPanel from "./FindPanel.vue";
import GoToLine from "./GoToLine.vue";
import { useOpenFilesStore, type OpenFile } from "./open-files-store";

const { file } = defineProps<{ file: OpenFile }>();
const emit = defineEmits<{ change: [] }>();

const { files, target } = storeToRefs(useOpenFilesStore());
const openTexts = () => files.value.map(({ doc }) => doc);

const settings = useSettingsStore();
const host = useTemplateRef<HTMLElement>("host");
let view: EditorView | null = null;
/** The file in the view. The property is already the next one, for a moment. */
let current = file;
/** What the view shows, for the panels on top of it. */
const shown = shallowRef<{ view: EditorView; state: EditorState } | null>(null);
const find = useTemplateRef<InstanceType<typeof FindPanel>>("find");
const replaces = shallowRef(false);
const isGoing = shallowRef(false);

function prepare(next: OpenFile) {
  if (next.state) return next.state;
  const state = createState(next.doc, openTexts);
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

/** The states outlive this view, so the view tells about changes and not they. */
function keep(view: EditorView) {
  const { state } = view;
  const changed = !state.doc.eq(current.doc);
  current.state = state;
  current.doc = state.doc;
  shown.value = { view, state };
  if (changed) emit("change");
}

function show(next: OpenFile) {
  if (!view) return;
  current = next;
  view.setState(prepare(next));
  view.dispatch({ effects: wrapLines(settings.editorWrapsLines) });
  if (next.scroll) view.dispatch({ effects: next.scroll });
  isGoing.value = false;
  if (!leavesFocus(host.value)) view.focus();
  goToTarget();
}

/** Selects what the user chose in a list, such as a result of the search. */
function goToTarget() {
  const place = target.value;
  if (!view || place?.path !== file.path) return;
  target.value = null;
  const { doc } = view.state;
  // The file can be shorter than it was.
  const { from, to } = doc.line(Math.min(doc.lines, Math.max(1, place.line)));
  const anchor = Math.min(to, from + place.column);
  view.dispatch({
    selection: { anchor, head: Math.min(to, anchor + place.length) },
    effects: EditorView.scrollIntoView(anchor, { y: "center" }),
  });
  if (!leavesFocus(host.value)) view.focus();
}
// After the view has changed to the file, or it would go there in the old one.
watch(target, goToTarget, { flush: "post" });

/** What is selected becomes the text to find. */
async function openFind(withReplace = false) {
  if (!view) return;
  isGoing.value = false;
  if (withReplace) replaces.value = true;
  openSearchPanel(view);
  await nextTick();
  find.value?.focus();
}

function selectedText(): string {
  if (!view) return "";
  const { from, to } = view.state.selection.main;
  const text = view.state.sliceDoc(from, Math.min(to, from + 200));
  return text.includes("\n") ? "" : text;
}

defineExpose({ openFind, goToLine: () => (isGoing.value = true), selectedText });

onMounted(() => {
  if (!host.value) return;
  view = new EditorView({
    parent: host.value,
    dispatchTransactions: (transactions, view) => {
      view.update(transactions);
      keep(view);
    },
  });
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
watch(
  () => settings.editorFontSize,
  () => view?.requestMeasure(),
  { flush: "post" },
);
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
  <div class="pane">
    <div ref="host" class="code" :style="{ '--editor-font-size': `${settings.editorFontSize}px` }" />
    <GoToLine v-if="isGoing && shown" class="panel" :view="shown.view" @close="isGoing = false" />
    <FindPanel
      v-else-if="shown && searchPanelOpen(shown.state)"
      ref="find"
      v-model:replaces="replaces"
      class="panel"
      v-bind="shown"
    />
  </div>
</template>

<style scoped>
.pane {
  position: relative;
  min-height: 0;
}

/* Floats over the code, so that nothing moves when it opens. */
.panel {
  position: absolute;
  top: var(--space-2);
  right: var(--space-3);
  z-index: 5;
}

.code {
  height: 100%;
  user-select: text;
  -webkit-user-select: text;
  cursor: text;
}
</style>
