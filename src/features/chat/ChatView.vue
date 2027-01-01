<script setup lang="ts">
import { storeToRefs } from "pinia";
import {
  computed,
  nextTick,
  onBeforeUnmount,
  onMounted,
  inject,
  provide,
  shallowReactive,
  shallowRef,
  useTemplateRef,
  watch,
} from "vue";
import { AnimatePresence, motion } from "motion-v";
import { Add, ArrowDown, Globe, Magnifier } from "reicon-vue";
import { useFileDrop } from "../../lib/file-drop";
import { PAGE_SHOWN } from "../../lib/page-shown";
import { hasMainModifier, shortcutLabel } from "../../lib/platform";
import { isBeside } from "../../ui/beside";
import { PICTURE_LOCAL } from "../../ui/markdown/local-links";
import { GLIDE, isMotionOff } from "../../ui/motion";
import IconButton from "../../ui/IconButton.vue";
import CatPerch from "../pet/CatPerch.vue";
import { filesOf } from "../project/api";
import { baseName, useProjectStore } from "../project/project-store";
import { useVoiceStore } from "../voice/voice-store";
import { useAgentsStore } from "./agents/agents-store";
import { useLimitsStore } from "./agents/limits-store";
import AgentMessage from "./AgentMessage.vue";
import AssignMenu from "./AssignMenu.vue";
import BackgroundTasks from "./BackgroundTasks.vue";
import { useChatsStore, type Assignee, type Chat, type Draft } from "./chats-store";
import {
  AUTO_CONTINUE_COMMAND,
  BY_THE_WAY_COMMAND,
  CLEAR_SUBAGENTS_COMMAND,
  RENAME_COMMAND,
  RESUME_COMMAND,
  SUBAGENTS_COMMAND,
  WHEN_IDLE_COMMAND,
  type ChatAction,
} from "./composer/commands";
import { OPEN_CHAT } from "./chat-links";
import { useChatDropStore } from "./chat-drop-store";
import Composer from "./composer/Composer.vue";
import { useDraftStore } from "./composer/draft-store";
import type { Approval, Choice, Mention, UserMessage as Question } from "./conversation";
import EditingNote from "./EditingNote.vue";
import FindInChat from "./FindInChat.vue";
import MessageMarks from "./MessageMarks.vue";
import LimitNotice from "./LimitNotice.vue";
import EarlierSessions from "./EarlierSessions.vue";
import { useShownMessages } from "./use-shown-messages";
import { useStickToBottom } from "./use-stick-to-bottom";
import SideNote from "./SideNote.vue";
import SubagentsPage from "./SubagentsPage.vue";
import SubagentView from "./SubagentView.vue";
import TrustQuestion from "./TrustQuestion.vue";
import { NOTHING, type Undo } from "./undo";
import UserMessage from "./UserMessage.vue";
import PassageBar from "./PassageBar.vue";
import { findPassage, GO_TO_PASSAGE, markPassage } from "./passages";
import IdleRuleNote from "./IdleRuleNote.vue";
import WaitingMessages from "./WaitingMessages.vue";
import WorkspaceRow from "./WorkspaceRow.vue";

/** Give it a key per chat. */
const {
  chat,
  isAside = false,
  actions,
  findMentions,
  readMention,
} = defineProps<{
  chat: Chat;
  /** In the right sidebar, beside what the center shows. */
  isAside?: boolean;
  /** Commands of the app, offered after a slash. */
  actions: ChatAction[];
  /** What the user can name after `@`, for the agent with this id. */
  findMentions: (agent: string, chat: Chat) => Promise<Mention[]>;
  /** Adds what the agent cannot look up itself. */
  readMention: (mention: Mention, chat: Chat) => Promise<Mention>;
}>();

const emit = defineEmits<{ openUsage: []; openChanges: []; openTask: [key: string]; openBrowser: [] }>();

const { project, openPath, folder, doubts } = storeToRefs(useProjectStore());
/** The branch, the changes and the trust that the app knows are those of the open chat. */
const isInFolder = computed(() => (chat.worktree ?? chat.project) === folder.value);

/** The path in the folder where the chat works, from a picture address. Null outside it. */
function picturePath(address: string, root: string): string | null {
  const [raw = ""] = address.split(/[?#]/);
  let decoded = raw;
  try {
    decoded = decodeURIComponent(raw);
  } catch {
    // A name with a percent sign that is not a code.
  }
  const inside = decoded.startsWith(`${root}/`) ? decoded.slice(root.length + 1) : decoded.replace(/^\/+/, "");
  const parts: string[] = [];
  for (const part of inside.split("/")) {
    if (part === "..") {
      if (parts.pop() === undefined) return null;
    } else if (part && part !== ".") {
      parts.push(part);
    }
  }
  return parts.join("/");
}

provide(PICTURE_LOCAL, async (address) => {
  const root = chat.worktree ?? chat.project;
  const path = picturePath(address, root);
  if (!path) throw new Error("This picture is not in the project.");
  return filesOf(root).picture(path);
});

const chats = useChatsStore();
/** What stands in the place of the messages. The left sidebar opens these too, but only in the center. */
const pages = isAside
  ? shallowReactive({
      shownSubagent: null as string | null,
      isManagingSubagents: false,
      isResuming: false,
    })
  : chats;
const agents = useAgentsStore();
const limits = useLimitsStore();
const drafts = useDraftStore();

const agent = computed(() => agents.agentOf(chat.setup));
watch(agent, (current) => limits.load(current), { immediate: true });
const limit = computed(() => limits.tightest(agent.value));

const view = useTemplateRef<HTMLElement>("view");
const scroller = useTemplateRef<HTMLElement>("scroller");
const content = useTemplateRef<HTMLElement>("content");
const composer = useTemplateRef<InstanceType<typeof Composer>>("composer");

const { shown, start, startTop, showEarlier, showFrom, showAll, keepPlace } = useShownMessages(() => chat, scroller);
const { isFollowing, onScroll, follow, leave } = useStickToBottom(scroller, content, startTop);
onBeforeUnmount(() => keepPlace(isFollowing.value));

const finder = useTemplateRef<InstanceType<typeof FindInChat>>("finder");
const isFinding = shallowRef(false);

async function openFind(text?: string) {
  await showAll(); // Only what is in the page can be found.
  isFinding.value = true;
  await nextTick();
  finder.value?.focus(text);
}

/** Goes to a message, which can be too far up to be in the page. */
async function goTo(index: number) {
  await showFrom(index);
  const message = content.value?.children[index - start.value];
  leave(() => message?.scrollIntoView({ block: "start" }));
}

const openChat = inject(OPEN_CHAT, null);

/** Goes to the words that were tagged, and marks them for a moment. */
async function goToPassage(passage: Mention) {
  const index = chat.messages.findIndex(({ id }) => id === passage.id);
  // A side chat shows only what was asked in it. The rest stands in the chat that it belongs to.
  if (chat.side && index < chat.side.from) {
    openChat?.(chat.side.of);
    chats.wanted = { chat: chat.side.of, passage };
    return;
  }
  if (index < 0) return void (chats.error = "These words are from a message that is no longer in this chat.");
  await goTo(index);
  const message = content.value?.children[index - start.value];
  const range = message && findPassage(message, passage);
  if (!range) return; // Folded or written anew, so the message is as near as it gets.
  markPassage(range);
  leave(() => range.startContainer.parentElement?.scrollIntoView({ block: "center" }));
}
provide(GO_TO_PASSAGE, goToPassage);

/** Goes to the message of the user before or after the place that is read. */
function goToOwn(by: 1 | -1) {
  const [room, list] = [scroller.value, content.value];
  if (!room || !list) return;
  const isBeyond = (index: number) => {
    const message = list.children[index - start.value];
    if (!message) return by < 0; // Too far up to be in the page.
    const place = room.getBoundingClientRect().top + parseFloat(getComputedStyle(message).scrollMarginTop);
    return (message.getBoundingClientRect().top - place) * by > 2; // Places are not whole pixels.
  };
  const found = chat.messages.flatMap(({ role }, index) => (role === "user" && isBeyond(index) ? [index] : []));
  const next = by < 0 ? found.pop() : found[0];
  // After the last one comes the end of the chat.
  if (by > 0 && (next === undefined || isFollowing.value)) follow();
  else if (next !== undefined) void goTo(next);
}

/** Whether nothing else wants the key: no menu, no dialog, and no field but an empty message box. */
function isFree(event: KeyboardEvent): boolean {
  if (event.isComposing || event.keyCode === 229) return false;
  if (document.querySelector("dialog[open], [role=menu]")) return false;
  const target = event.target as Element;
  // The editor there marks each Escape as handled, also when it did nothing.
  if (composer.value?.isIdleAt(target)) return true;
  return !event.defaultPrevented && !target.closest("input, textarea, select, [contenteditable]");
}

const voice = useVoiceStore();

function handleEscape(event: KeyboardEvent) {
  if (event.repeat || !isFree(event)) return;
  if (voice.recording === chat.id) {
    event.preventDefault();
    return voice.cancel(chat.id);
  }
  // Without a view, another page is in the place of the chat.
  if (turns.value.length > 0) pages.shownSubagent = null;
  else if (!view.value) return;
  else if (isFinding.value) closeFind();
  else if (chat.isWorking) chats.stop(chat.id);
  else return;
  event.preventDefault();
}

/** A hidden space of the right sidebar is kept alive, and takes no keys. */
const pageShown = inject(PAGE_SHOWN, null);

function handleKey(event: KeyboardEvent) {
  if (pageShown?.value === false) return;
  // Two chats can be open. Another view in the center has the keys that nobody else takes.
  if (isBeside(event.target as Element) !== isAside) return;
  if (event.key === "Escape") return handleEscape(event);
  const by = event.key === "ArrowUp" ? -1 : event.key === "ArrowDown" ? 1 : 0;
  if (by !== 0) {
    if (!event.altKey || event.shiftKey || event.ctrlKey || event.metaKey || !view.value || !isFree(event)) return;
    event.preventDefault();
    return goToOwn(by);
  }
  if (event.code !== "KeyF" || !hasMainModifier(event) || event.shiftKey || event.altKey) return;
  if (!content.value || chat.messages.length === 0) return;
  event.preventDefault();
  void openFind();
}

function closeFind() {
  isFinding.value = false;
  composer.value?.focus();
}
onMounted(() => {
  window.addEventListener("keydown", handleKey);
  // What the search in the left sidebar found here.
  watch(
    [() => chats.wanted, () => chat.isLoaded],
    async ([wanted, isLoaded]) => {
      if (wanted?.chat !== chat.id || !isLoaded) return;
      chats.wanted = null;
      // The new message box takes the focus one frame after it is there.
      await nextTick();
      await new Promise(requestAnimationFrame);
      if (wanted.passage) void goToPassage(wanted.passage);
      else void openFind(wanted.text);
    },
    { immediate: true, flush: "post" },
  );
});
onBeforeUnmount(() => window.removeEventListener("keydown", handleKey));
const { isOver } = useFileDrop(view, (paths) => composer.value?.attachPaths(paths));

const chatDrop = useChatDropStore();
watch(
  () => chatDrop.dropped,
  (dropped) => {
    if (dropped?.onto !== chat.id) return;
    chatDrop.dropped = null;
    composer.value?.mention(dropped.mention);
  },
);

async function read(draft: Draft): Promise<Draft> {
  const pieces = draft.content.map((piece) => (typeof piece === "string" ? piece : readMention(piece, chat)));
  return { ...draft, content: await Promise.all(pieces) };
}

/** Where the menu with the subagents is. Null while it is closed. */
const assignMenu = shallowRef<{ x: number; y: number } | null>(null);
/** The waiting message that it is for. Without one, it is for the message box. The choice comes after the menu closed. */
let assigned: string | undefined;

function openAssignMenu(button: HTMLElement, waiting?: string) {
  const { left, top } = button.getBoundingClientRect();
  assignMenu.value = { x: left, y: top - 4 };
  assigned = waiting;
}

async function assign(to: Assignee) {
  composer.value?.focus();
  if (assigned) return chats.assign(chat.id, assigned, to);
  const draft = composer.value?.take();
  if (!draft) return;
  try {
    await chats.assignDraft(chat.id, await chats.hold(chat.id, () => read(draft)), to);
  } catch (reason) {
    composer.value?.restore({ ...draft, id: "", role: "user" });
    chats.error = `The message was not given to a subagent. ${reason instanceof Error ? reason.message : reason}`;
  }
}

function closeAssignMenu(isCancelled: boolean) {
  assignMenu.value = null;
  if (isCancelled) composer.value?.focus();
}

/** The command, and what was written after it. */
const BY_THE_WAY = /^\/btw(?=\s|$)\s*/;

/** The question after the command. Null for another message. */
function sideQuestion(draft: Draft): Draft | null {
  if (chat.side || chat.messages.length === 0) return null;
  if (draft.command === "btw") return { ...draft, command: undefined };
  const [first, ...rest] = draft.content;
  if (draft.command || typeof first !== "string" || !BY_THE_WAY.test(first)) return null;
  return { ...draft, content: [first.replace(BY_THE_WAY, ""), ...rest].filter((piece) => piece !== "") };
}

async function send(draft: Draft) {
  const restoreDraft = (reason: unknown, intoEdit = false) => {
    const back = { ...draft, id: "", role: "user" as const };
    // The user can be in another chat by now, and then this view is gone.
    if (composer.value) composer.value.restore(back);
    else drafts.restore(chat.id, back);
    const message = reason instanceof Error ? reason.message : String(reason);
    if (intoEdit) editProblem.value = `The message was not sent. ${message}`;
    else chats.error = `The message was not sent. ${message}`;
  };

  let whole: Draft;
  try {
    const question = sideQuestion(draft);
    if (question) {
      const isEmpty = question.content.length === 0 && question.attachments.length === 0;
      const ready = isEmpty ? undefined : await chats.hold(chat.id, () => read(question));
      return void chats.askAside(chat.id, ready);
    }
    // The user can open another chat while the mentions are read.
    whole = await chats.hold(chat.id, () => read(draft));
  } catch (reason) {
    restoreDraft(reason, Boolean(chat.editing && !chat.isWorking));
    return;
  }

  if (chat.editing && !chat.isWorking) {
    try {
      isReplacing.value = true;
      await chats.sendInstead(chat.id, chat.editing.id, whole, undo.value);
    } catch (reason) {
      restoreDraft(reason, true);
      refusals.value++;
      return;
    } finally {
      isReplacing.value = false;
    }
    undo.value = NOTHING;
  } else {
    chat.editing = undefined;
    chats.send(chat.id, whole);
  }
  editProblem.value = "";
  follow();
}

const undo = shallowRef<Undo>(NOTHING);
const editProblem = shallowRef("");
const isReplacing = shallowRef(false);
/** After one, the note looks at the files again. */
const refusals = shallowRef(0);

/** Back in the message box. What was there comes back when the user stops. */
function edit(message: Question) {
  const before = chat.editing ? chat.editing.before : (composer.value?.take() ?? null);
  undo.value = NOTHING;
  chat.editing = { id: message.id, before };
  composer.value?.restore(message);
}

function stopEditing() {
  const before = chat.editing?.before;
  chat.editing = undefined;
  undo.value = NOTHING;
  editProblem.value = "";
  composer.value?.take();
  if (before) composer.value?.restore({ ...before, id: "", role: "user" });
  else composer.value?.focus();
}

/** Back in the message box. What was there waits in its place. */
function editWaiting(message: Question) {
  void chats.takeBack(chat.id, message.id, () => {
    chats.replaceWaiting(chat.id, message.id, composer.value?.take() ?? null);
    composer.value?.restore(message);
  });
}

function removeWaiting(id: string) {
  void chats.takeBack(chat.id, id, () => chats.replaceWaiting(chat.id, id, null));
}

/** The subagent whose work is shown instead of the chat. */
const turns = computed(() => (pages.shownSubagent ? chats.threadOf(chat, pages.shownSubagent) : []));
// The left sidebar marks the last turn.
watch(
  () => turns.value[turns.value.length - 1]?.id,
  (id) => id && (pages.shownSubagent = id),
);

function answer(approval: Approval, choice: Choice) {
  chats.answerApproval(chat.id, approval, choice);
  composer.value?.focus();
}

/** Shows the earlier sessions, in a chat that is still empty. */
function resume() {
  if (chat.messages.length > 0) chats.create(chat.project);
  pages.isResuming = true;
}

/** Opens the list too, so that the user sees what went and can bring it back. */
function clearSubagents() {
  pages.isManagingSubagents = true;
  chats.clearSubagents(chat.id);
}

const isWritingRule = shallowRef(false);
watch(
  () => {
    const { document, attachments } = drafts.draftOf(chat.id);
    return [document.value, attachments.value];
  },
  () => chats.stayAwake(chat.id),
);

const sideOf = computed(() => chat.side && (chats.chatOf(chat.side.of)?.title ?? "the other chat"));

const ownActions = computed<ChatAction[]>(() => [
  // Without a message there is nothing to name it after, or to go on with.
  ...(chat.messages.length > 0
    ? [
        // One is enough. A side chat of a side chat would only be hard to find.
        ...(chat.side ? [] : [{ ...BY_THE_WAY_COMMAND, run: () => void chats.askAside(chat.id) }]),
        { ...RENAME_COMMAND, run: () => void chats.nameByContent(chat.id) },
        { ...AUTO_CONTINUE_COMMAND, run: () => void chats.goOnAfterLimit(chat.id) },
      ]
    : []),
  { ...WHEN_IDLE_COMMAND, run: () => (isWritingRule.value = true) },
  // It begins in the place of an empty chat, which is in the center.
  ...(isAside ? [] : [{ ...RESUME_COMMAND, run: resume }]),
  { ...SUBAGENTS_COMMAND, run: () => (pages.isManagingSubagents = true) },
  { ...CLEAR_SUBAGENTS_COMMAND, run: clearSubagents },
  ...actions,
]);

async function startWriting() {
  await nextTick(); // The message box takes the place of the question.
  composer.value?.focus();
}

function startNew() {
  if (isAside) return void chats.createAside(chat.project);
  chats.create(chat.project);
  composer.value?.focus();
}
</script>

<template>
  <SubagentView
    v-if="turns.length > 0"
    :key="turns[0].id"
    :chat="chat"
    :turns="turns"
    @close="pages.shownSubagent = null"
  />
  <SubagentsPage
    v-else-if="pages.isManagingSubagents"
    data-glide="center"
    :chat="chat"
    @close="pages.isManagingSubagents = false"
  />
  <EarlierSessions
    v-else-if="pages.isResuming && chat.messages.length === 0"
    data-glide="center"
    :project="chat.project"
    @close="pages.isResuming = false"
  />
  <section v-else ref="view" class="chat" aria-label="Chat" :data-takes-chats="composer ? chat.id : undefined">
    <header v-if="chat.messages.length > 0 && !isAside" class="header" data-tauri-drag-region>
      <template v-if="project">
        <span class="project">{{ project.name }}</span>
        <span class="separator" aria-hidden="true">/</span>
      </template>
      <h1 class="title" :title="chat.title">
        {{ chat.isNaming ? "Finding a name…" : chat.title }}
      </h1>
      <CatPerch place="title" />
      <span class="buttons" data-glide="end">
        <IconButton :icon="Magnifier" label="Find in this chat" :shortcut="shortcutLabel('F')" @click="openFind()" />
        <IconButton :icon="Add" label="New chat" @click="startNew" />
      </span>
    </header>
    <FindInChat
      v-if="isFinding"
      ref="finder"
      class="finder"
      data-glide="end"
      :content="content"
      @go="leave"
      @close="closeFind"
    />
    <MessageMarks
      v-if="!chat.side"
      :messages="chat.messages"
      :start="start"
      :scroller="scroller"
      :content="content"
      @go="goTo"
    />
    <div ref="scroller" class="scroller" data-glide="center" @scroll.passive="(onScroll(), showEarlier())">
      <div v-if="chat.isLoaded && shown.length === 0" class="empty">
        <p v-if="chat.side" class="side">
          Ask anything about “{{ sideOf }}”. That chat goes on, and hears nothing of it.
        </p>
        <slot v-else name="empty" />
      </div>
      <div ref="content" class="messages" role="log">
        <template v-for="(message, i) in shown" :key="message.id">
          <UserMessage
            v-if="message.role === 'user'"
            :message="message"
            :can-edit="!chat.isWorking && !chats.isMoving(chat.id)"
            @edit="edit(message)"
          />
          <AgentMessage
            v-else
            :message="message"
            :is-last="start + i === chat.messages.length - 1"
            :can-retry="start + i === chat.messages.length - 1 && shown[i - 1]?.role === 'user'"
            :goes-on-at="start + i === chat.messages.length - 1 ? chat.goesOnAt : undefined"
            @retry="chats.retry(chat.id)"
            @go-on="chats.goOnAfterFailure(chat.id)"
            @ask-again="chats.askAgain(chat.id)"
            @stay="chats.stayAfterLimit(chat.id)"
            @stop="chats.stop(chat.id)"
            @answer="answer"
            @reply="composer?.reply({ agent: message.agent, text: $event })"
            @branch="chats.branch(chat.id, message.id)"
            @open-subagent="pages.shownSubagent = $event"
            @stop-subagent="chats.stopSubagent(chat.id, $event)"
          />
        </template>
      </div>
    </div>

    <PassageBar
      :list="content"
      :scroller="scroller"
      :message-at="(index) => shown[index]"
      :can-ask-aside="!chat.side"
      @ask="composer?.mention($event)"
      @ask-aside="chats.askAside(chat.id, undefined, [$event, ' '])"
    />

    <div class="footer" data-glide="center">
      <div class="above">
        <!-- It comes up from the message box, and goes back with the scroll. -->
        <AnimatePresence>
          <motion.button
            v-if="!isFollowing && shown.length > 0"
            type="button"
            class="jump"
            :class="{ asks: chats.isWaiting(chat) }"
            :initial="{ opacity: 0, y: 12, scale: 0.94 }"
            :animate="{ opacity: 1, y: 0, scale: 1 }"
            :exit="{ opacity: 0, y: 12, scale: 0.94 }"
            :while-press="{ scale: 0.96 }"
            :transition="{ type: 'spring', bounce: 0, visualDuration: isMotionOff() ? 0 : GLIDE.quick }"
            @click="follow"
          >
            {{ chats.isWaiting(chat) ? `${agent.name} needs you` : "Jump to latest" }}
            <ArrowDown class="jump-arrow" :size="14" aria-hidden="true" />
          </motion.button>
        </AnimatePresence>
      </div>
      <p v-if="chats.error" class="notice problem" role="alert">
        {{ chats.error }}
      </p>
      <p v-if="drafts.error" class="notice problem" role="alert">{{ drafts.error }}</p>
      <p v-if="chat.isArchived" class="notice archived">
        This chat is archived.
        <button type="button" class="restore" @click="chats.setArchived(chat.id, false)">Restore it</button>
      </p>
      <WaitingMessages
        v-if="chat.isLoaded && chat.queue.length > 0"
        :messages="chat.queue"
        :steering="chat.steering"
        :is-working="chat.isWorking"
        :can-take-back="agent.canTakeBack"
        @assign="(id, button) => openAssignMenu(button, id)"
        @send="chats.sendNow(chat.id, $event)"
        @move-up="chats.moveWaitingUp(chat.id, $event)"
        @edit="editWaiting"
        @remove="removeWaiting"
      />
      <div class="facts">
        <SideNote v-if="chat.side" @keep="chats.keep(chat.id)" />
        <WorkspaceRow
          v-else-if="chat.isLoaded && isInFolder"
          :chat="chat"
          @close="composer?.focus()"
          @open-changes="emit('openChanges')"
          @add="composer?.append([$event])"
        />
        <!-- Its feet stand on the message box, which begins below the space of the line. -->
        <CatPerch v-if="!isAside && chat.isLoaded" place="message" :drop="6" />
        <IdleRuleNote
          v-if="chat.isLoaded && (chat.idleRule || isWritingRule)"
          v-model:is-writing="isWritingRule"
          :rule="chat.idleRule"
          :runs-at="chat.idleAt"
          :can-run="chats.canRunIdleRule(chat)"
          @set="chats.setIdleRule(chat.id, $event)"
          @run="chats.runIdleRule(chat.id)"
          @close="composer?.focus()"
        />
        <button
          v-if="chat.browser && !chat.side && chat.project === openPath"
          type="button"
          class="browser"
          @click="emit('openBrowser')"
        >
          <Globe :size="14" aria-hidden="true" />
          Browser
        </button>
        <BackgroundTasks
          v-if="chat.tasks.length > 0"
          :chat="chat"
          @close="composer?.focus()"
          @open="emit('openTask', $event)"
        />
        <LimitNotice v-if="limit" :agent="agent.name" :window="limit" @open-usage="emit('openUsage')" />
      </div>
      <TrustQuestion
        v-if="doubts && isInFolder"
        :starts="doubts"
        :name="baseName(folder ?? '')"
        @trusted="startWriting"
      />
      <!-- A chat that could not be read must not be written over. -->
      <Composer
        v-else-if="chat.isLoaded"
        ref="composer"
        :chat-id="chat.id"
        :project="chat.project"
        :setup="chat.setup"
        :context="chat.context"
        :is-working="chat.isWorking"
        :is-drop-target="isOver || chatDrop.over === chat.id"
        :actions="ownActions"
        :find-mentions="(agent) => findMentions(agent, chat)"
        @send="send"
        @assign="openAssignMenu"
        @stop="chats.stop(chat.id)"
        @clear="startNew"
        @set-up="chats.setUp(chat.id, $event)"
        @open-usage="emit('openUsage')"
      >
        <p v-if="editProblem" class="notice problem" role="alert">{{ editProblem }}</p>
        <EditingNote
          v-if="chat.editing"
          :key="`${chat.editing.id} ${refusals}`"
          v-model="undo"
          :is-replacing="isReplacing"
          :chat="chat"
          :from="chat.editing.id"
          @cancel="stopEditing"
        />
      </Composer>
      <AssignMenu v-if="assignMenu" :chat="chat" v-bind="assignMenu" @choose="assign" @close="closeAssignMenu" />
    </div>
  </section>
</template>

<style scoped>
.chat {
  position: relative;
  display: flex;
  flex-direction: column;
  height: 100%;
}

.header {
  display: flex;
  flex: none;
  align-items: center;
  gap: var(--space-2);
  height: var(--header-height);
  padding-inline: var(--space-4) var(--space-1);
  font-size: var(--text-small);
  white-space: nowrap;
}

/* The text must not block moving the window. */
.header > :not(.buttons) {
  pointer-events: none;
}

.project {
  color: var(--text-secondary);
}

.separator {
  color: var(--text-tertiary);
}

.title {
  margin: 0;
  overflow: hidden;
  font-size: inherit;
  font-weight: 500;
  text-overflow: ellipsis;
}

.buttons {
  display: flex;
  margin-left: auto;
}

.scroller {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  overflow-anchor: none; /* Following new content is done by hand. */
}

.side {
  max-width: 36ch;
  margin: 0;
  color: var(--text-tertiary);
  font-size: var(--text-small);
  text-align: center;
  text-wrap: balance;
}

.empty {
  display: grid;
  place-content: center;
  justify-items: center;
  gap: var(--space-6);
  height: 100%;
  padding: var(--space-6);
}

/* Over the messages, below the title. */
.finder {
  position: absolute;
  top: calc(var(--header-height) + var(--space-1));
  right: var(--space-3);
  z-index: 1;
}

.messages {
  display: grid;
  user-select: text;
  -webkit-user-select: text;
  gap: calc(var(--space-6) + var(--space-2));
  max-width: var(--composer-width);
  margin-inline: auto;
  /* Room for the marks at the left edge, as far as the space beside the messages does not give it. */
  padding-inline: clamp(var(--space-4), 36px - (100% - var(--composer-width)) / 2, 36px) var(--space-4);
}

.messages:not(:empty) {
  padding-block: var(--space-6);
}

.messages > * {
  min-width: 0;
  scroll-margin-top: var(--space-6);
}

/* As wide as the bottom bar, and as far above it as the bar is from the edge. */
.footer {
  position: relative;
  /* Not the whole view: with each new width, the engine looks at all that is in a container again,
     and in a long chat that takes several frames. */
  container: center / inline-size;
  width: 100%;
  max-width: calc(var(--composer-width) + 2 * var(--space-3));
  margin-inline: auto;
  padding: 0 var(--space-3) calc(var(--bottom-bar-clearance) - var(--space-1));
}

.above {
  position: absolute;
  inset: auto 0 calc(100% + var(--space-2));
  display: flex;
  justify-content: center;
  pointer-events: none;
}

.jump {
  display: flex;
  align-items: center;
  gap: var(--space-1);
  height: 30px;
  padding-inline: var(--space-3) var(--space-2);
  border: 0;
  border-radius: 15px;
  /* Opaque, so the message behind it does not show through. */
  background: var(--bg-raised);
  box-shadow: var(--shadow-panel);
  color: var(--text-secondary);
  font: inherit;
  font-size: var(--text-small);
  font-weight: 500;
  pointer-events: auto;
  transition: color var(--duration-fast) var(--ease-out);
}

.jump:hover {
  color: var(--text-primary);
}

.jump.asks {
  color: var(--accent-text);
}

.jump-arrow {
  transition: transform var(--duration-fast) var(--ease-out);
}

/* It points to where it goes. */
.jump:hover .jump-arrow {
  transform: translateY(2px);
}

.archived {
  color: var(--text-tertiary);
}

.restore {
  padding: 0;
  border: 0;
  background: none;
  color: var(--text-secondary);
  font: inherit;
  text-decoration: underline;
  text-underline-offset: 3px;
}

.restore:hover {
  color: var(--text-primary);
}

/* One line: where the agent works, and how much of the limit is left. */
.facts {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  padding: 0 var(--space-2) var(--space-1);
}

/* Like the buttons of the other facts. */
.browser {
  display: flex;
  flex: none;
  align-items: center;
  gap: var(--space-1);
  height: 24px;
  margin-left: auto;
  padding-inline: var(--space-2);
  border: 0;
  border-radius: var(--radius-medium);
  background: none;
  color: var(--text-secondary);
  font: inherit;
  font-size: var(--text-small);
}

.browser:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

/* Only the first one goes to the end of the line. */
.browser + :deep(*) {
  margin-left: 0;
}

/* It needs the whole line. */
:deep(.gone) + .strip {
  display: none;
}

.facts:empty {
  display: none;
}

.notice {
  margin: 0;
  padding: 0 var(--space-3) var(--space-2);
  color: var(--text-secondary);
  font-size: var(--text-small);
}

.problem {
  color: var(--text-danger);
}

.quiet {
  padding: var(--space-1);
  border: 0;
  border-radius: var(--radius-small);
  background: none;
  color: var(--text-secondary);
  font-size: var(--text-small);
  text-decoration: underline;
  text-decoration-color: var(--border-strong);
  text-underline-offset: 3px;
}

.quiet:hover {
  color: var(--text-primary);
}
</style>
