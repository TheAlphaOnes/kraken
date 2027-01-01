<script setup lang="ts">
import { computed, inject, onMounted, useId, useTemplateRef, shallowRef, watch, watchEffect } from "vue";
import Document from "@tiptap/extension-document";
import HardBreak from "@tiptap/extension-hard-break";
import MentionNode from "@tiptap/extension-mention";
import Paragraph from "@tiptap/extension-paragraph";
import Text from "@tiptap/extension-text";
import { Placeholder, UndoRedo } from "@tiptap/extensions";
import { Fragment, Slice, type ResolvedPos } from "@tiptap/pm/model";
import { EditorContent, useEditor, VueNodeViewRenderer } from "@tiptap/vue-3";
import { Add, ArrowUp, FileText, Folder, UserAdd, X } from "reicon-vue";
import { chooseFolder, droppedFolders } from "../../../lib/file-drop";
import { hasMainModifier } from "../../../lib/platform";
import { useSettingsStore } from "../../../lib/settings";
import { leavesFocus } from "../../../ui/beside";
import { PAGE_SHOWN } from "../../../lib/page-shown";
import ContextMenu from "../../../ui/ContextMenu.vue";
import IconButton from "../../../ui/IconButton.vue";
import SuggestionMenu from "../../../ui/suggestions/SuggestionMenu.vue";
import { useAgentsStore, type Setup } from "../agents/agents-store";
import VoiceButton from "../../voice/VoiceButton.vue";
import { createLiveWords } from "../../voice/live-words";
import { useDictation } from "../../voice/use-dictation";
import { isBusy, useVoiceStore } from "../../voice/voice-store";
import VoiceBar from "../../voice/VoiceBar.vue";
import VoiceProblem from "../../voice/VoiceProblem.vue";
import AttachmentList from "../AttachmentList.vue";
import {
  attachmentFromFile,
  attachmentFromFolder,
  attachmentFromPath,
  problemWith,
  releasePreview,
} from "../attachments";
import type { Context, Draft } from "../chats-store";
import type { Mention, Reply, UserMessage } from "../conversation";
import QuotedReply from "../QuotedReply.vue";
import type { ChatAction } from "./commands";
import { chipOf, readContent } from "./content";
import ContextRing from "./ContextRing.vue";
import ComposerDrawer from "./ComposerDrawer.vue";
import { useDraftStore } from "./draft-store";
import EffortPicker from "./EffortPicker.vue";
import LiquidMetal from "./LiquidMetal.vue";
import MentionChip from "./MentionChip.vue";
import ModelPicker from "./ModelPicker.vue";
import ModePicker from "./ModePicker.vue";
import { PICKER_COMMANDS } from "./commands";
import { insertChip, useSuggestions } from "./use-suggestions";

/** Give it a key per chat. Each chat has its own unsent message. */
const { chatId, project, setup, context, isWorking, isDropTarget, actions, findMentions } = defineProps<{
  chatId: string;
  /** The path of the project of the chat, which can be another one than the open one. */
  project: string;
  /** Who answers the next message, and how. */
  setup: Setup;
  context?: Context;
  isWorking: boolean;
  isDropTarget: boolean;
  actions: ChatAction[];
  findMentions: (agent: string) => Promise<Mention[]>;
}>();

const emit = defineEmits<{
  send: [draft: Draft];
  /** To a subagent. The menu opens at the button. */
  assign: [button: HTMLElement];
  stop: [];
  clear: [];
  setUp: [setup: Setup];
  openUsage: [];
}>();

const settings = useSettingsStore();
const agents = useAgentsStore();
const drafts = useDraftStore();
const { document: savedDocument, attachments, replyTo } = drafts.draftOf(chatId);

const menuId = useId();
const picker = useTemplateRef<HTMLInputElement>("picker");

const modelPicker = useTemplateRef<InstanceType<typeof ModelPicker>>("modelPicker");
const effortPicker = useTemplateRef<InstanceType<typeof EffortPicker>>("effortPicker");
const modePicker = useTemplateRef<InstanceType<typeof ModePicker>>("modePicker");

const { items, activeIndex, isOpen, query, trigger, choose, options, skillProblem, commandProblem } = useSuggestions({
  actions: () => [
    { ...PICKER_COMMANDS.model, run: () => modelPicker.value?.show() },
    { ...PICKER_COMMANDS.effort, run: () => effortPicker.value?.show() },
    { ...PICKER_COMMANDS.permissions, run: () => modePicker.value?.show() },
    ...actions,
  ],
  findMentions: () => findMentions(agents.agentOf(setup).id),
  findSkills: () => agents.findSkills(agents.agentOf(setup), project),
  findCommands: () => agents.findCommands(agents.agentOf(setup), project),
  agentName: () => agents.agentOf(setup).name,
  clear: () => emit("clear"),
});

const MENUS: Readonly<Record<string, { label: string; emptyText: string }>> = {
  "/": { label: "Commands", emptyText: "No command has this name." },
  "@": { label: "Mention", emptyText: "Nothing has this name." },
  $: { label: "Skills", emptyText: "No skill has this name." },
};
const menu = computed(() => MENUS[trigger.value ?? "/"]);

// Asked early, so that the menu opens without a wait. It tells of a problem itself.
watch([() => setup.agent, () => project], () => agents.findSkills(agents.agentOf(setup), project).catch(() => {}), {
  immediate: true,
});

/** What the agents call it. */
const SUMMARIZE = "compact";
const canSummarize = shallowRef(false);
watch(
  [() => setup.agent, () => project],
  async (_now, _before, onCleanup) => {
    let isOld = false;
    onCleanup(() => (isOld = true));
    canSummarize.value = false;
    // The menu of the commands tells of a problem itself.
    const commands = await agents.findCommands(agents.agentOf(setup), project).catch(() => []);
    if (!isOld) canSummarize.value = commands.some(({ id }) => id === SUMMARIZE);
  },
  { immediate: true },
);

const Chip = MentionNode.extend({
  addAttributes() {
    return {
      ...this.parent?.(),
      kind: { default: "file" },
      // So that a chip can be cut and put somewhere else.
      quote: {
        default: null,
        parseHTML: (element) => JSON.parse(element.getAttribute("data-quote") ?? "null"),
        renderHTML: ({ quote }) => (quote ? { "data-quote": JSON.stringify(quote) } : {}),
      },
    };
  },
  addNodeView() {
    return VueNodeViewRenderer(MentionChip);
  },
});

const isEmpty = shallowRef(true);
const liveWords = createLiveWords((text) => drafts.append(chatId, [text]));

const editor = useEditor({
  content: savedDocument.value,
  extensions: [
    Document,
    Paragraph,
    Text,
    HardBreak,
    UndoRedo,
    liveWords.extension,
    Placeholder.configure({
      placeholder: "Plan, build, / for commands, @ for context, $ for skills",
    }),
    Chip.configure({
      HTMLAttributes: { class: "chip" },
      suggestions: options,
      renderText: ({ node }) => `${node.attrs.mentionSuggestionChar}${node.attrs.label}`,
    }),
  ],
  editorProps: {
    attributes: {
      class: "field",
      "aria-label": "Message",
      "aria-multiline": "true",
      role: "textbox",
    },
    handleKeyDown: (_, event) => handleKey(event),
    clipboardTextParser: (text, $context) => keepLines(text, $context),
    handlePaste: (_, event) => attachFiles(event.clipboardData?.files),
  },
  onCreate: ({ editor: created }) => {
    isEmpty.value = !created.getText().trim();
  },
  onUpdate: ({ editor: updated }) => {
    isEmpty.value = !updated.getText().trim();
    savedDocument.value = updated.getJSON();
  },
});

const sendLabel = computed(() => (isWorking && !agents.agentOf(setup).canSteer ? "Send after this reply" : "Send"));
const canSend = computed(() => !isEmpty.value || attachments.value.length > 0 || isBusy(dictation.value));

// The focus stays in the editor, so it must name the highlighted option.
watchEffect(() => {
  const field = editor.value?.view.dom;
  if (!field) return;
  if (isOpen.value && items.value.length > 0) {
    field.setAttribute("aria-controls", menuId);
    field.setAttribute("aria-activedescendant", `${menuId}-${activeIndex.value}`);
  } else {
    field.removeAttribute("aria-controls");
    field.removeAttribute("aria-activedescendant");
  }
});

/** What the user says shows at the cursor. It goes to the unsent message when the box is gone. */
const voice = useVoiceStore();
/** A space of the right sidebar stays alive when it goes out of sight. */
const pageShown = inject(PAGE_SHOWN, null);
// When the box is gone or out of sight, the recording stops.
const dictation = useDictation(chatId, liveWords, editor, () => pageShown?.value !== false);
/** The user sent it while they still spoke. It goes out when all of it is written. */
const sendsWhenWritten = shallowRef(false);
watch(dictation, (now) => {
  if (!sendsWhenWritten.value || isBusy(now)) return;
  sendsWhenWritten.value = false;
  if (!now?.problem) send();
});

function handleKey(event: KeyboardEvent): boolean {
  if (event.key === "Escape" && voice.recording === chatId) {
    // Else it would also stop the agent.
    event.stopPropagation();
    voice.cancel(chatId);
    return true;
  }
  // The menu takes it, and nothing outside should.
  if (event.key === "Escape" && isOpen.value) event.stopPropagation();
  // 229: WebKit reports the Enter that ends an input method this way.
  if (event.key !== "Enter" || event.isComposing || event.keyCode === 229) return false;
  if (isOpen.value && items.value.length > 0) return false; // The menu takes it.
  const wantsSend = settings.chatSendKey === "enter" ? !event.shiftKey && !event.altKey : hasMainModifier(event);
  if (wantsSend) send();
  else if (event.altKey || event.ctrlKey || event.metaKey) editor.value?.commands.setHardBreak();
  else return false;
  return true;
}

/** Keeps empty lines, which the editor would drop from pasted text. */
function keepLines(text: string, { doc }: ResolvedPos): Slice {
  const { paragraph } = doc.type.schema.nodes;
  const lines = text
    .split(/\r\n?|\n/)
    .map((line) => paragraph.create(null, line ? doc.type.schema.text(line) : undefined));
  return new Slice(Fragment.fromArray(lines), 1, 1);
}

function send() {
  if (isBusy(dictation.value)) {
    sendsWhenWritten.value = true;
    return voice.stop();
  }
  const draft = take();
  if (draft) emit("send", draft);
  focus();
}

/** Empties the box. Null when there was nothing in it. */
function take(): Draft | null {
  if (!canSend.value || !editor.value) return null;
  const { command, content } = readContent(editor.value.getJSON());
  if (!command && content.length === 0 && attachments.value.length === 0) return null;
  const draft = { command, content, attachments: attachments.value, replyTo: replyTo.value };
  replyTo.value = undefined;
  attachments.value = []; // The message owns them now.
  attachProblems.value = [];
  editor.value.commands.clearContent(true);
  return draft;
}

/** Puts a message back in the box, in place of what is there. */
function restore(message: UserMessage) {
  drafts.restore(chatId, message);
  editor.value?.commands.setContent(savedDocument.value, { emitUpdate: true });
  focus();
}

/** Adds to what is there. */
function append(content: UserMessage["content"]) {
  drafts.append(chatId, content);
  editor.value?.commands.setContent(savedDocument.value, { emitUpdate: true });
  focus();
}

/** At the cursor, as if the user had chosen it after `@`. */
function mention(one: Mention) {
  if (!editor.value) return;
  const { from, to, $from } = editor.value.state.selection;
  const before = $from.parent.textBetween(0, $from.parentOffset, undefined, "\ufffc");
  if (before && !/\s$/.test(before)) editor.value.commands.insertContentAt(from, " ");
  const moved = editor.value.state.selection.from - from;
  insertChip(editor.value, { from: from + moved, to: to + moved }, chipOf(one));
}

function attachFiles(files: FileList | null | undefined): boolean {
  if (!files?.length) return false;
  void addFiles([...files]);
  return true;
}

/** The files that could not be attached, and why. */
const attachProblems = shallowRef<string[]>([]);
async function addFiles(files: File[]) {
  const problems = await Promise.all(files.map(problemWith));
  const good = files.filter((_, i) => !problems[i]);
  attachments.value = [...attachments.value, ...good.map(attachmentFromFile)];
  attachProblems.value = problems.filter((problem) => problem !== null);
}

async function attachPaths(paths: string[]) {
  attachProblems.value = [];
  const known = new Set(attachments.value.map(({ path }) => path));
  const folders = new Set(await droppedFolders(paths));
  const added = await Promise.all(
    paths
      .filter((path) => !known.has(path))
      .map((path) => (folders.has(path) ? attachmentFromFolder(path) : attachmentFromPath(path))),
  );
  attachments.value = [...attachments.value, ...added];
  focus();
}

function detach(id: string) {
  attachments.value.filter((item) => item.id === id).forEach(releasePreview);
  attachments.value = attachments.value.filter((item) => item.id !== id);
  focus();
}

function pickFiles(event: Event) {
  const input = event.target as HTMLInputElement;
  attachFiles(input.files);
  input.value = ""; // The same file can be picked again.
  focus();
}

async function pickFolder() {
  const path = await chooseFolder();
  if (path && !attachments.value.some((item) => item.path === path))
    attachments.value = [...attachments.value, attachmentFromFolder(path)];
  focus();
}

/** Where the menu of the button is. Null while it is closed. */
const attachMenu = shallowRef<{ x: number; y: number } | null>(null);
const ATTACH_ITEMS = [
  { label: "Files…", icon: FileText, run: () => picker.value?.click() },
  { label: "Folder…", icon: Folder, run: () => void pickFolder() },
];
function openAttachMenu(event: MouseEvent) {
  const { left, top } = (event.currentTarget as HTMLElement).getBoundingClientRect();
  attachMenu.value = { x: left, y: top - 4 };
}
function closeAttachMenu(isCancelled: boolean) {
  attachMenu.value = null;
  if (isCancelled) focus();
}

/** The agent still knows the whole reply, so the start of a long one is enough. */
const LONGEST_QUOTE = 2000;

function reply({ agent, text }: Reply) {
  replyTo.value = { agent, text: text.length > LONGEST_QUOTE ? `${text.slice(0, LONGEST_QUOTE)}…` : text };
  focus();
}

function cancelReply() {
  replyTo.value = undefined;
  focus();
}

function focus() {
  editor.value?.commands.focus();
}

/** Whether a key was pressed in the message box while nothing is in it. */
const isIdleAt = (target: Node) => !canSend.value && Boolean(editor.value?.view.dom.contains(target));

const root = useTemplateRef<HTMLElement>("root");
onMounted(() => {
  if (!leavesFocus(root.value)) editor.value?.commands.focus("end");
});
defineExpose({ focus, isIdleAt, attachPaths, reply, take, restore, append, mention });
</script>

<template>
  <div ref="root" class="composer" :class="{ 'drop-target': isDropTarget }">
    <ComposerDrawer :open="isOpen">
      <SuggestionMenu
        :id="menuId"
        class="suggestions"
        :items="items"
        :active-index="activeIndex"
        :query="query"
        :label="menu.label"
        :empty-text="(trigger === '$' && skillProblem) || (trigger === '/' && commandProblem) || menu.emptyText"
        @choose="choose"
        @point="activeIndex = $event"
      />
    </ComposerDrawer>
    <slot />
    <QuotedReply v-if="replyTo" class="replying" :reply="replyTo">
      <IconButton small :icon="X" label="Remove the reply" @click="cancelReply" />
    </QuotedReply>
    <AttachmentList
      v-if="attachments.length > 0"
      class="attached"
      :attachments="attachments"
      removable
      @remove="detach"
    />
    <div v-if="attachProblems.length > 0" class="attach-problem" role="alert">
      <div>
        <p v-for="text in attachProblems" :key="text">{{ text }}</p>
      </div>
      <IconButton small :icon="X" label="Hide" @click="attachProblems = []" />
    </div>
    <VoiceProblem v-if="dictation?.problem" :id="chatId" :dictation="dictation" @discarded="focus" />
    <EditorContent class="editor" :editor="editor" />
    <div v-if="dictation && isBusy(dictation)" class="row">
      <VoiceBar :id="chatId" :dictation="dictation" @used="focus" />
      <button type="button" class="send" :aria-label="sendLabel" :title="sendLabel" @click="send">
        <LiquidMetal />
        <ArrowUp :size="18" aria-hidden="true" />
      </button>
    </div>
    <div v-else class="row">
      <IconButton :icon="Add" label="Attach" aria-haspopup="menu" @click="openAttachMenu" />
      <ContextMenu
        v-if="attachMenu"
        v-bind="attachMenu"
        is-above
        :items="ATTACH_ITEMS"
        label="Attach"
        @close="closeAttachMenu"
      />
      <input
        ref="picker"
        class="file-picker"
        type="file"
        multiple
        tabindex="-1"
        aria-hidden="true"
        @change="pickFiles"
      />
      <ModelPicker class="model" ref="modelPicker" :setup="setup" @close="focus" @change="emit('setUp', $event)" />
      <EffortPicker class="effort" ref="effortPicker" :setup="setup" @close="focus" @change="emit('setUp', $event)" />
      <ModePicker ref="modePicker" :setup="setup" @close="focus" @change="emit('setUp', $event)" />
      <ContextRing
        class="context"
        :agent="agents.agentOf(setup)"
        :context="context"
        :can-summarize="canSummarize"
        @close="focus"
        @summarize="emit('send', { command: SUMMARIZE, content: [], attachments: [] })"
        @open-usage="emit('openUsage')"
      />
      <VoiceButton :id="chatId" @used="focus" />
      <IconButton
        v-if="isWorking && canSend"
        :icon="UserAdd"
        label="Give to a subagent"
        aria-haspopup="menu"
        @click="emit('assign', $event.currentTarget as HTMLElement)"
      />
      <button
        v-if="isWorking && !canSend"
        type="button"
        class="send"
        aria-label="Stop"
        title="Stop (Esc)"
        @click="emit('stop')"
      >
        <LiquidMetal />
        <span class="stop-mark" />
      </button>
      <button
        v-else
        type="button"
        class="send"
        :aria-label="sendLabel"
        :title="sendLabel"
        :disabled="!canSend"
        @click="send"
      >
        <LiquidMetal :running="canSend" />
        <ArrowUp :size="18" aria-hidden="true" />
      </button>
    </div>
  </div>
</template>

<style scoped>
.composer {
  position: relative;
  padding: var(--space-2);
  border-radius: 16px;
  background: var(--bg-root);
  box-shadow: var(--shadow-panel);
  transition:
    background-color var(--duration-fast) var(--ease-out),
    border-radius var(--duration-fast) var(--ease-out);
}

/* The sidebar has the color that it has in the center. */
[data-beside] .composer {
  background: var(--bg-panel);
}

/* No change on focus. The cursor already shows it. */
.composer.drop-target {
  background: var(--bg-raised);
}

/* One surface with an open drawer. */
.composer:has([data-drawer]:not(.drawer-leave-active)) {
  border-top-left-radius: 0;
  border-top-right-radius: 0;
}

.suggestions {
  max-height: 320px;
}

.replying {
  padding: 0 0 var(--space-1) var(--space-2);
}

.attached {
  padding: var(--space-1) var(--space-1) var(--space-2);
}

.row {
  display: flex;
  align-items: center;
  gap: var(--space-1);
}

.file-picker {
  display: none;
}

.attach-problem {
  display: flex;
  align-items: start;
  justify-content: space-between;
  gap: var(--space-2);
  padding: var(--space-2) var(--space-2) 0 var(--space-4);
  color: var(--text-danger);
  font-size: var(--text-small);
  overflow-wrap: anywhere;
}

.attach-problem p {
  margin: 0;
}

.editor {
  max-height: 240px;
  overflow-y: auto;
}

.editor :deep(.field) {
  padding: var(--space-1) var(--space-2) var(--space-3);
  outline: none;
  line-height: 22px;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.editor :deep(p) {
  margin: 0;
}

.editor:has(:deep(.live-word)) :deep(p.is-editor-empty:first-child::before) {
  content: none;
}

.editor :deep(p.is-editor-empty:first-child::before) {
  content: attr(data-placeholder);
  float: left;
  max-width: 100%;
  height: 0;
  overflow: visible;
  color: var(--text-tertiary);
  pointer-events: none;
}

@container center (max-width: 396px) {
  /* The agent says more than the effort, which gives way first. */
  .model {
    flex: none;
    max-width: 45%;
  }

  .row .effort {
    flex: 0 1 auto;
    min-width: 0;
  }

  .editor :deep(p.is-editor-empty:first-child::before) {
    display: block;
    float: none;
    height: 22px;
    margin-bottom: -22px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
}

.editor :deep(.chip) {
  padding: 1px 5px;
  border-radius: var(--radius-small);
  background: var(--bg-selected);
  color: var(--accent-text);
  font-weight: 500;
}

/* The chip is drawn by a component, inside the node that the editor selects. */
.editor :deep(.ProseMirror-selectednode .chip) {
  box-shadow: 0 0 0 1px var(--border-strong);
}

.context {
  margin-left: auto;
}

/* The shader draws the metal. This is the fallback under it and the shape. */
.send {
  position: relative;
  display: grid;
  flex: none;
  place-items: center;
  width: var(--control-size);
  height: var(--control-size);
  padding: 0;
  border: 0;
  border-radius: 50%;
  isolation: isolate;
  background: linear-gradient(145deg, #f3f6fa 10%, #9aa4b7 50%, #e7ecf3 90%);
  color: #000;
  box-shadow:
    inset 0 1px 1px rgba(255, 255, 255, 0.9),
    inset 0 -2px 3px rgba(10, 12, 22, 0.45),
    0 1px 2px rgba(0, 0, 0, 0.35);
  transition:
    box-shadow var(--duration-fast) var(--ease-out),
    filter var(--duration-fast) var(--ease-out),
    transform var(--duration-fast) var(--ease-out);
}

.send::after {
  content: "";
  position: absolute;
  inset: calc((var(--control-size) - var(--hit-target)) / 2);
}

.send > :deep(svg) {
  position: relative;
  z-index: 1;
}

/* A hair of stroke so the ink stays black at 18px on the bright metal. */
.send :deep(svg path) {
  stroke: currentColor;
  stroke-width: 1.1;
  stroke-linejoin: round;
}

.send:hover {
  filter: brightness(1.07) saturate(1.08);
  box-shadow:
    inset 0 1px 1px rgba(255, 255, 255, 0.95),
    inset 0 -2px 3px rgba(10, 12, 22, 0.4),
    0 0 0 1px color-mix(in srgb, var(--accent) 70%, transparent),
    0 0 14px color-mix(in srgb, var(--accent) 50%, transparent),
    0 1px 2px rgba(0, 0, 0, 0.35);
}

.send:active {
  transform: scale(0.94);
  filter: brightness(1.12);
}

.send:disabled {
  opacity: 0.42;
  filter: saturate(0.55);
  pointer-events: none;
}

.stop-mark {
  position: relative;
  z-index: 1;
  width: 10px;
  height: 10px;
  border-radius: 2px;
  background: currentColor;
}
</style>
