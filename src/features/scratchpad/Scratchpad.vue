<script setup lang="ts">
import { onBeforeUnmount, onMounted, shallowRef, useId, useTemplateRef, watch } from "vue";
import { Extension, type JSONContent } from "@tiptap/core";
import { Placeholder } from "@tiptap/extensions";
import { Selection } from "@tiptap/pm/state";
import Suggestion from "@tiptap/suggestion";
import { Editor, EditorContent } from "@tiptap/vue-3";
import { readDroppedPicture, useFileDrop } from "../../lib/file-drop";
import { beforeLeaving } from "../../lib/leaving";
import SuggestionMenu from "../../ui/suggestions/SuggestionMenu.vue";
import { useSuggestionMenu } from "../../ui/suggestions/use-suggestion-menu";
import { createLiveWords } from "../voice/live-words";
import { useDictation } from "../voice/use-dictation";
import VoiceBar from "../voice/VoiceBar.vue";
import VoiceButton from "../voice/VoiceButton.vue";
import VoiceProblem from "../voice/VoiceProblem.vue";
import { isBusy, useVoiceStore } from "../voice/voice-store";
import { blockCommands } from "./commands";
import { NOTE_EXTENSIONS, addWords, loadNotes, register, saveNotes } from "./notes";
import PictureTools from "./PictureTools.vue";
import { readPicture, type NotePicture } from "./pictures";
import TableTools from "./TableTools.vue";

/** Give it a key per project. Each one has its own notes. */
const { project, isShown } = defineProps<{ project: string; isShown: boolean }>();

const STORE_DELAY = 400;
const MENU_HEIGHT = 340;

const menuId = useId();
const picker = useTemplateRef<HTMLInputElement>("picker");
const area = useTemplateRef<HTMLElement>("area");
const problem = shallowRef<string | null>(null);
/** Apart, because notes that are saved do not solve it. It goes with the next picture. */
const pictureProblem = shallowRef<string | null>(null);
const editor = shallowRef<Editor>();
const { items, activeIndex, isOpen, query, place, choose, optionsFor } = useSuggestionMenu();

let timer: number | undefined;
let isGone = false;
let unregister = () => {};

const voice = useVoiceStore();
/** The same for each scratchpad of the project, so that one finds what another one began. */
const voiceId = `notes:${project}`;
/** For words that come when this scratchpad is gone. */
const addLate = (text: string) =>
  addWords(project, text).catch((reason) => Promise.reject(`Could not save your notes: ${String(reason)}`));
const liveWords = createLiveWords(addLate, { isDocument: true });
// Before the notes are saved for the last time below, so that the words that are ready are in them.
const dictation = useDictation(voiceId, liveWords, editor, () => isShown);

let hadFocus = false;
/** Without a cursor of the user, what they say goes to the end. */
function goToEnd() {
  const current = editor.value;
  if (!current || hadFocus) return;
  // The empty line at the end comes with the first change of any kind.
  current.view.dispatch(current.state.tr);
  current.commands.setTextSelection(Selection.atEnd(current.state.doc).from);
}
// At once, before the button gives the notes the focus.
watch(
  () => !!dictation.value,
  (isOn) => isOn && goToEnd(),
  { flush: "sync" },
);

const focus = () => editor.value?.commands.focus();

function handleEscape(event: KeyboardEvent) {
  // The menu of the slash closes first.
  if (voice.recording !== voiceId || isOpen.value) return;
  // Else it would also stop the agent.
  event.preventDefault();
  event.stopPropagation();
  voice.cancel(voiceId);
}

const SlashMenu = Extension.create({
  name: "slashMenu",
  addProseMirrorPlugins() {
    return [
      Suggestion({
        editor: this.editor,
        ...optionsFor("/", () => blockCommands(this.editor.isActive("table"), () => picker.value?.click())),
      }),
    ];
  },
});

async function store() {
  window.clearTimeout(timer);
  timer = undefined;
  if (!editor.value) return;
  try {
    await saveNotes(project, editor.value.getJSON());
    problem.value = null;
  } catch (reason) {
    problem.value = `Could not save your notes: ${String(reason)}`;
  }
}

/** Puts them at the cursor, or at `at`, in the order that they came in. */
async function addPictures(reading: Promise<NotePicture>[], at?: number) {
  const read = await Promise.allSettled(reading);
  const failed = read.find((result) => result.status === "rejected");
  pictureProblem.value = failed ? (failed.reason as Error).message : null;
  const pictures = read.flatMap((result) => (result.status === "fulfilled" ? [result.value] : []));
  const current = editor.value;
  if (!current || pictures.length === 0) return;
  // After a picture that is chosen, and not in its place.
  const place = Math.min(at ?? current.state.selection.to, current.state.doc.content.size);
  const content = pictures.map((attrs) => ({ type: "image", attrs }));
  current.chain().focus().insertContentAt(place, content).scrollIntoView().run();
}

function addFiles(files: FileList | null | undefined): boolean {
  const pictures = Array.from(files ?? []).filter(({ type }) => type.startsWith("image/"));
  if (pictures.length > 0) void addPictures(pictures.map(readPicture));
  return pictures.length > 0;
}

async function readPath(path: string): Promise<NotePicture> {
  const file = await readDroppedPicture(path);
  if (!file) throw new Error(`“${path.split(/[\\/]/).pop()}” is not a picture that the notes can show.`);
  return readPicture(file);
}

const root = useTemplateRef<HTMLElement>("root");
const { isOver } = useFileDrop(root, (paths, { x, y }) => {
  if (isShown) void addPictures(paths.map(readPath), editor.value?.view.posAtCoords({ left: x, top: y })?.pos);
});

function pickPictures(event: Event) {
  const input = event.target as HTMLInputElement;
  addFiles(input.files);
  input.value = ""; // The same picture can be picked again.
}

/** Below the slash, or above it when there is no room. */
function menuStyle() {
  const at = place.value;
  if (!at) return {};
  const fits = at.bottom + MENU_HEIGHT < window.innerHeight;
  return {
    left: `${Math.min(at.left, window.innerWidth - 232)}px`,
    ...(fits ? { top: `${at.bottom + 4}px` } : { bottom: `${window.innerHeight - at.top + 4}px` }),
  };
}

onMounted(async () => {
  let content: JSONContent | undefined;
  try {
    content = await loadNotes(project);
  } catch (reason) {
    // Without this, typing would replace notes that could not be read.
    problem.value = `Could not open your notes: ${String(reason)}`;
    return;
  }
  if (isGone) return;
  editor.value = new Editor({
    content,
    extensions: [
      ...NOTE_EXTENSIONS,
      Placeholder.configure({ placeholder: "Write anything. Press / for lists, code and more." }),
      SlashMenu,
      liveWords.extension,
    ],
    onFocus: () => void (hadFocus = true),
    editorProps: {
      attributes: { class: "notes", "aria-label": "Scratchpad", "aria-multiline": "true", role: "textbox" },
      handlePaste: (_, event) => addFiles(event.clipboardData?.files),
    },
    onUpdate: () => {
      window.clearTimeout(timer);
      timer = window.setTimeout(store, STORE_DELAY);
    },
  });
  unregister = register(project, editor.value);
  // Something said before this scratchpad was here may still be coming.
  if (dictation.value) goToEnd();
});

const forget = beforeLeaving(() => timer !== undefined && store());
onBeforeUnmount(() => {
  forget();
  isGone = true;
  unregister();
  if (timer !== undefined) void store();
  editor.value?.destroy();
});
</script>

<template>
  <section
    ref="root"
    class="scratchpad"
    :class="{ over: isOver }"
    aria-label="Scratchpad"
    :data-dictation="voiceId"
    @keydown.esc.capture="handleEscape"
  >
    <header class="header" data-tauri-drag-region>
      <h2 class="title">Scratchpad</h2>
      <VoiceButton
        v-if="editor"
        :id="voiceId"
        class="speak"
        :class="{ recording: voice.recording === voiceId }"
        small
        @used="focus"
      />
    </header>
    <p v-if="problem" class="problem" role="alert">{{ problem }}</p>
    <p v-if="pictureProblem" class="problem" role="alert">{{ pictureProblem }}</p>
    <div ref="area" class="content">
      <EditorContent v-if="editor" class="editor" :editor="editor" />
      <TableTools v-if="editor && area" :editor="editor" :area="area" />
      <PictureTools v-if="editor && area" :editor="editor" :area="area" />
    </div>
    <div v-if="dictation && (dictation.problem || isBusy(dictation))" class="voice">
      <VoiceProblem v-if="dictation.problem" :id="voiceId" :dictation="dictation" @discarded="focus" />
      <div v-if="isBusy(dictation)" class="voice-row">
        <VoiceBar :id="voiceId" :dictation="dictation" @used="focus" />
      </div>
    </div>
    <input ref="picker" hidden type="file" accept="image/*" multiple @change="pickPictures" />
    <Teleport to="body">
      <SuggestionMenu
        v-if="isOpen"
        :id="menuId"
        class="scratchpad-menu"
        :style="menuStyle()"
        :items="items"
        :active-index="activeIndex"
        :query="query"
        label="Blocks"
        empty-text="Nothing has this name."
        @choose="choose"
        @point="activeIndex = $event"
      />
    </Teleport>
  </section>
</template>

<style scoped>
.scratchpad {
  display: flex;
  flex-direction: column;
  height: 100%;
}

.header {
  display: flex;
  flex: none;
  align-items: center;
  height: var(--header-height);
  justify-content: space-between;
  gap: var(--space-2);
  padding-inline: var(--space-4) var(--space-2);
}

/* Calm until the user is here. It can still take the focus. */
.speak {
  flex: none;
  opacity: 0;
  transition:
    opacity var(--duration-fast) var(--ease-out),
    background-color var(--duration-fast) var(--ease-out);
}

.scratchpad:is(:hover, :focus-within) .speak,
.speak.recording {
  opacity: 1;
}

.voice {
  flex: none;
}

.voice-row {
  display: flex;
  padding: var(--space-1) var(--space-2) var(--space-2);
}

.title {
  margin: 0;
  font-size: var(--text-small);
  font-weight: 600;
  pointer-events: none; /* Lets the header behind it drag the window. */
}

.problem {
  margin: 0;
  padding: 0 var(--space-4) var(--space-2);
  color: var(--text-danger);
  font-size: var(--text-small);
}

.scratchpad-menu {
  position: fixed;
  z-index: 100;
  width: 220px;
  border-radius: var(--radius-large);
  background: var(--bg-raised);
  box-shadow: var(--shadow-overlay);
}

.content {
  position: relative;
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  transition: background-color var(--duration-fast) var(--ease-out);
}

/* A picture can be dropped here. */
.over .content {
  background: var(--bg-hover);
}

.editor {
  height: 100%;
}

.content :deep(.notes) {
  min-height: 100%;
  padding: 0 var(--space-4) var(--space-6);
  outline: none;
  font-size: var(--text-small);
  line-height: 1.6;
  overflow-wrap: anywhere;
  cursor: text;
  user-select: text;
  -webkit-user-select: text;
}

.content :deep(.notes:has(.live-word) p.is-editor-empty:first-child::before) {
  content: none;
}

.content :deep(.notes > *) {
  margin: 0 0 var(--space-2);
}

.content :deep(p.is-editor-empty:first-child::before) {
  content: attr(data-placeholder);
  float: left;
  height: 0;
  color: var(--text-tertiary);
  pointer-events: none;
}

.content :deep(:is(h1, h2, h3)) {
  padding-top: var(--space-2);
  font-size: var(--text-small);
  font-weight: 650;
  line-height: 1.35;
}

.content :deep(h1) {
  font-size: var(--text-heading);
}

.content :deep(p) {
  margin: 0;
}

.content :deep(:is(ul, ol)) {
  padding-left: 20px;
}

.content :deep(ul[data-type="taskList"]) {
  padding: 0;
  list-style: none;
}

.content :deep(ul[data-type="taskList"] li) {
  display: flex;
  gap: var(--space-2);
}

.content :deep(ul[data-type="taskList"] li > div) {
  flex: 1;
  min-width: 0;
}

.content :deep(ul[data-type="taskList"] input) {
  margin: 4px 0 0;
  accent-color: var(--accent);
}

.content :deep(li[data-checked="true"] > div) {
  color: var(--text-tertiary);
  text-decoration: line-through;
}

.content :deep(code) {
  padding: 1px 4px;
  border-radius: var(--radius-small);
  background: var(--bg-hover);
  font: 12px var(--font-mono);
}

.content :deep(pre) {
  padding: var(--space-2) var(--space-3);
  border-radius: var(--radius-medium);
  background: var(--bg-hover);
  overflow-x: auto;
}

.content :deep(pre code) {
  padding: 0;
  background: none;
}

.content :deep(blockquote) {
  padding-left: var(--space-3);
  border-left: 2px solid var(--border-strong);
  color: var(--text-secondary);
}

.content :deep(hr) {
  border: 0;
  border-top: 1px solid var(--border-default);
}

.content :deep(img) {
  display: block;
  max-width: 100%;
  border-radius: var(--radius-medium);
  cursor: default;
}

.content :deep(.ProseMirror-selectednode) {
  outline: 2px solid var(--accent);
}

.content :deep(table) {
  width: 100%;
  /* Room for the edge that adds a row. */
  margin-bottom: 20px;
  border-collapse: collapse;
  table-layout: fixed;
}

.content :deep(:is(td, th)) {
  padding: var(--space-1) var(--space-2);
  border: 1px solid var(--border-default);
  text-align: left;
  vertical-align: top;
}

.content :deep(a) {
  color: var(--accent-text);
}
</style>
