<script setup lang="ts">
import { useSettingsPageStore } from "../../features/settings/settings-page-store";
import { storeToRefs } from "pinia";
import { computed, defineAsyncComponent, inject, nextTick, provide, shallowRef, watch } from "vue";
import ChangedFiles from "../../features/changes/ChangedFiles.vue";
import { useChangesStore } from "../../features/changes/changes-store";
import { useChatsStore } from "../../features/chat/chats-store";
import type { ChatAction } from "../../features/chat/composer/commands";
import type { UserMessage } from "../../features/chat/conversation";
import { isDirty, useOpenFilesStore } from "../../features/editor/open-files-store";
import type { Match } from "../../features/project/api";
import { baseName, useProjectStore } from "../../features/project/project-store";
import { PAGE_SHOWN } from "../../lib/page-shown";
import { OPEN_LOCAL } from "../../ui/markdown/local-links";
import { commentsAsContent, findMentions, readMention } from "../chat-context";
import type { ViewId } from "../views";
import SideFiles from "./SideFiles.vue";
import SideHeader from "./SideHeader.vue";
import { useSpacesStore, type Space } from "./spaces-store";

/** One app that the user opened in the right sidebar. */
const { space, isVisible, chatActions } = defineProps<{
  space: Space;
  /** It can be seen now, also while it moves. */
  isVisible: boolean;
  chatActions: ChatAction[];
}>();
const emit = defineEmits<{
  file: [path: string, place?: Pick<Match, "line" | "column" | "length">];
  view: [view: ViewId];
  message: [content: UserMessage["content"]];
  chat: [];
  task: [key: string, chat: string];
  /** A file for the message box of the open chat. */
  attach: [file: File];
}>();

const ChatView = defineAsyncComponent(() => import("../../features/chat/ChatView.vue"));
const EditorView = defineAsyncComponent(() => import("../../features/editor/EditorView.vue"));
const ChangesView = defineAsyncComponent(() => import("../../features/changes/ChangesView.vue"));
const TerminalView = defineAsyncComponent(() => import("../../features/terminal/TerminalView.vue"));
const WebView = defineAsyncComponent(() => import("../../features/web/WebView.vue"));
const DrawingSessions = defineAsyncComponent(() => import("../../features/diagrams/DrawingSessions.vue"));
const DiagramView = defineAsyncComponent(() => import("../../features/diagrams/DiagramView.vue"));
const ChatSubagents = defineAsyncComponent(() => import("../../features/chat/ChatSubagents.vue"));
const ProjectRuns = defineAsyncComponent(() => import("../../features/github/ProjectRuns.vue"));
const ProjectItems = defineAsyncComponent(() => import("../../features/github/ProjectItems.vue"));
const SimulatorView = defineAsyncComponent(() => import("../../features/devices/SimulatorView.vue"));

const spaces = useSpacesStore();
const { settled, fresh, area, shownApp } = storeToRefs(spaces);
const isSettled = computed(() => settled.value === space.id);
/** A terminal and a drawing are first made when the space stands still, and then stay with it. */
const hasSettled = shallowRef(isSettled.value);
watch(isSettled, (now) => {
  if (now) hasSettled.value = true;
});
watch(
  () => `${space.app}:${space.target ?? ""}`,
  () => (hasSettled.value = isSettled.value),
);
provide(
  PAGE_SHOWN,
  computed(() => isVisible),
);
/** Only what the user just opened may take the focus from the center. */
const beside = computed(() => (fresh.value === space.id ? "opened" : "still"));

const chats = useChatsStore();
const { active } = storeToRefs(chats);
const chat = computed(() => (space.app === "chat" && space.target ? chats.chatOf(space.target) : null));
// After a start, its messages are not there yet.
watch(chat, (chat) => chat && chats.readSoon(chat), { immediate: true });

const projects = useProjectStore();
const openLocal = inject(OPEN_LOCAL, null);
/** A file that the agent named. The editor shows only those of the open folder, so that of the chat opens first. */
provide(OPEN_LOCAL, async (address) => {
  const { value } = chat;
  const isThere = () => !value || (value.worktree ?? value.project) === projects.folder;
  if (value && !isThere()) {
    await projects.open(value.project);
    if (projects.openPath !== value.project) return; // The project says why.
    if (!isThere()) chats.open(value.id);
    await nextTick(); // The editor follows the folder.
  }
  openLocal?.(address);
});

const openFiles = useOpenFilesStore();
const file = computed(() => (space.app === "files" && space.target ? openFiles.fileOf(space.target) : undefined));

const { active: change } = storeToRefs(useChangesStore());
/** The changes show their list, or one file of it. */
const isDiff = shallowRef(false);

const title = computed(() => spaces.titleOf(space));
const list = computed(() => ({ files: "All files", draw: "All drawings" })[space.app as string]);

function showChat(id: string) {
  chats.open(id);
  emit("chat");
}

async function enlarge() {
  const project = chat.value?.project;
  if (project && project !== projects.openPath) {
    // Before its project opens, because this space goes with the one from before.
    emit("chat");
    await projects.open(project);
    if (projects.openPath !== project) return; // The project says why.
  }
  const view = spaces.moveToCenter(space);
  if (view === "agent") emit("chat");
  else if (view) emit("view", view);
}

function manageWeb() {
  useSettingsPageStore().page = "web";
  emit("view", "settings");
}
</script>

<template>
  <!-- Stays in place, so that its open folders do too. -->
  <div v-if="space.app === 'files'" v-show="space.target === null" class="list">
    <SideFiles @open="openFiles.openAside" />
  </div>

  <div v-if="space.target !== null" class="one" :class="space.app" :data-beside="beside">
    <SideHeader
      :title="title"
      :detail="space.app === 'files' ? space.target : undefined"
      :note="file && isDirty(file) ? 'Not saved' : spaces.strangerOf(space)"
      :back="list"
      @back="spaces.goBack(space)"
      @enlarge="enlarge"
    />
    <template v-if="space.app === 'chat'">
      <ChatView
        v-if="chat"
        :key="chat.id"
        class="fills"
        :chat="chat"
        is-aside
        :actions="chatActions"
        :find-mentions="findMentions"
        :read-mention="readMention"
        @open-usage="emit('view', 'usage')"
        @open-changes="emit('view', 'changes')"
        @open-task="emit('task', $event, chat.id)"
        @open-browser="spaces.showAgentBrowser(chat.id)"
      />
      <p v-else class="gone">This chat is no longer there.</p>
    </template>
    <EditorView v-else-if="space.app === 'files' && file" class="fills" :only="space.target" />
    <p v-else-if="space.app === 'files'" class="gone">This file is no longer there.</p>
    <TerminalView
      v-else-if="space.app === 'terminal' && hasSettled"
      :key="space.target"
      class="fills"
      :only="Number(space.target)"
    />
    <WebView
      v-else-if="space.app === 'web' && isSettled && isVisible"
      :key="`web:${space.target}`"
      class="fills"
      :only="space.target"
      @manage="manageWeb"
      @chat="showChat"
    />
    <DiagramView
      v-else-if="space.app === 'draw' && hasSettled"
      :key="`draw:${space.target}`"
      class="fills"
      :only="space.target"
    />
  </div>

  <DrawingSessions v-else-if="space.app === 'draw'" is-aside />
  <template v-else-if="space.app === 'changes'">
    <!-- The center shows the chosen file already. -->
    <div v-if="isDiff && change && area !== 'changes'" class="one" :data-beside="beside">
      <SideHeader
        :title="baseName(change.path)"
        :detail="change.path"
        back="All changed files"
        @back="isDiff = false"
        @enlarge="enlarge"
      />
      <ChangesView
        class="fills"
        :agent="active?.setup.agent"
        @open="emit('file', $event)"
        @send="emit('message', commentsAsContent($event))"
      />
    </div>
    <ChangedFiles v-else :agent="active?.setup.agent" @open="isDiff = true" @ask="emit('message', [$event])" />
  </template>
  <ChatSubagents v-else-if="space.app === 'subagents'" :chat="active" />
  <ProjectItems
    v-else-if="space.app === 'pulls' || space.app === 'issues'"
    :project="space.place"
    :kind="space.app === 'pulls' ? 'pullRequest' : 'issue'"
    @chat="emit('chat')"
  />
  <ProjectRuns
    v-else-if="space.app === 'actions'"
    :project="space.place"
    :is-visible="isVisible"
    @chat="emit('chat')"
  />
  <SimulatorView
    v-else-if="space.app === 'simulator'"
    :is-visible="isVisible && shownApp === 'simulator'"
    @picture="emit('attach', $event)"
  />
</template>

<style scoped>
/* The views keep room for the bottom bar and the tabs of the center, which are not here. */
.one {
  --bottom-bar-clearance: var(--space-2);
  --editor-tabs-height: 0px;
  display: flex;
  flex-direction: column;
  height: 100%;
}

.list {
  height: 100%;
}

/* The line numbers have the color of the place behind them. */
.files {
  --bg-panel: var(--bg-root);
}

/* Not a name that a view has for a part of its own, because its rules would count here too. */
.fills {
  flex: 1;
  height: auto;
  min-height: 0;
}

.gone {
  margin: 0;
  padding: var(--space-1) var(--space-4);
  color: var(--text-secondary);
  font-size: var(--text-small);
}
</style>
