<script setup lang="ts">
import { storeToRefs } from "pinia";
import {
  defineAsyncComponent,
  nextTick,
  onBeforeUnmount,
  onMounted,
  provide,
  shallowRef,
  useTemplateRef,
  watch,
  watchEffect,
} from "vue";
import ChangedFiles from "../features/changes/ChangedFiles.vue";
import { useAgentsStore } from "../features/chat/agents/agents-store";
import BrowserPreview from "../features/chat/BrowserPreview.vue";
import { useChatsStore } from "../features/chat/chats-store";
import WorktreesPage from "../features/chat/WorktreesPage.vue";
import { useWorktreesStore } from "../features/chat/worktrees-store";
import { useDraftStore } from "../features/chat/composer/draft-store";
import type { UserMessage } from "../features/chat/conversation";
import { useOpenFilesStore } from "../features/editor/open-files-store";
import CloneRepository from "../features/project/CloneRepository.vue";
import FileTree from "../features/project/FileTree.vue";
import ProjectSearch from "../features/project/ProjectSearch.vue";
import type { Match } from "../features/project/api";
import { useProjectStore } from "../features/project/project-store";
import { useTaskTerminalsStore } from "../features/terminal/task-terminals-store";
import { useTerminalsStore } from "../features/terminal/terminals-store";
import { useWebStore } from "../features/web/web-store";
import { onNotificationOpened } from "../lib/notify";
import { hasMainModifier, isMac } from "../lib/platform";
import WelcomeBanner from "../ui/WelcomeBanner.vue";
import { commentsAsContent, findMentions, readMention, useChatActions } from "./chat-context";
import ProjectList from "./ProjectList.vue";
import { OPEN_LOCAL, splitAddress } from "../ui/markdown/local-links";
import { RUN_COMMAND } from "../ui/markdown/run-command";
import LeaveQuestion from "./LeaveQuestion.vue";
import SplashScreen from "./SplashScreen.vue";
import AppShell from "./shell/AppShell.vue";
import ViewStage from "./ViewStage.vue";
import { isOwnView, type ViewId } from "./views";

// Loaded on first use, because the drawing engine is large.
const DiagramView = defineAsyncComponent(() => import("../features/diagrams/DiagramView.vue"));
const TerminalView = defineAsyncComponent(() => import("../features/terminal/TerminalView.vue"));
const SettingsView = defineAsyncComponent(() => import("../features/settings/SettingsView.vue"));
const UsageView = defineAsyncComponent(() => import("../features/usage/UsageView.vue"));
const ToolboxView = defineAsyncComponent(() => import("../features/toolbox/ToolboxView.vue"));
const ChatView = defineAsyncComponent(() => import("../features/chat/ChatView.vue"));
const ChangesView = defineAsyncComponent(() => import("../features/changes/ChangesView.vue"));
const EditorView = defineAsyncComponent(() => import("../features/editor/EditorView.vue"));

const WebView = defineAsyncComponent(() => import("../features/web/WebView.vue"));
const WebPages = defineAsyncComponent(() => import("../features/web/WebPages.vue"));
const GithubView = defineAsyncComponent(() => import("../features/github/GithubView.vue"));
const Scratchpad = defineAsyncComponent(() => import("../features/scratchpad/Scratchpad.vue"));
const DrawingSessions = defineAsyncComponent(() => import("../features/diagrams/DrawingSessions.vue"));
const TerminalSessions = defineAsyncComponent(() => import("../features/terminal/TerminalSessions.vue"));

const activeView = shallowRef<ViewId>("agent");
const chatActions = useChatActions(activeView);

const shell = useTemplateRef("shell");
const tree = useTemplateRef("tree");
const projects = useProjectStore();
const { openPath, folder, isCloning } = storeToRefs(projects);
// The clone page belongs to the Agent view. Leaving it keeps the clone in the sidebar.
watch(activeView, (view) => {
  if (view !== "agent") isCloning.value = false;
});
const chats = useChatsStore();
const { active: chat } = storeToRefs(chats);
const drafts = useDraftStore();
const openFiles = useOpenFilesStore();
const { activePath } = storeToRefs(openFiles);
const { isOpen: showsWorktrees } = storeToRefs(useWorktreesStore());
const { open, handleRename, handleRemoval } = openFiles;

/** A file that an agent named in a chat. */
provide(OPEN_LOCAL, (address) => {
  const { path, line } = splitAddress(address);
  // Agents also write the whole path. The editor opens only what is in the project.
  const inProject = folder.value && path.startsWith(`${folder.value}/`) ? path.slice(folder.value.length + 1) : path;
  openFile(inProject.replace(/^\.\//, ""), line ? { line, column: 0, length: 0 } : undefined);
});

function openFile(path: string, place?: Pick<Match, "line" | "column" | "length">) {
  activeView.value = "editor";
  void open(path, place && { line: place.line, column: place.column, length: place.length });
}

const editor = useTemplateRef<{ selectedText: () => string }>("editor");
const search = useTemplateRef("search");
/** The search takes the place of the file tree. */
const isSearching = shallowRef(false);

async function searchProject() {
  const text = editor.value?.selectedText();
  activeView.value = "editor";
  shell.value?.showRight();
  isSearching.value = true;
  await nextTick(); // A hidden field cannot take the focus.
  void search.value?.focus(text);
}

/** Puts something in the message box of the open chat. The user sends it. */
function addToMessage(content: UserMessage["content"]) {
  if (!chat.value) return;
  drafts.append(chat.value.id, content);
  chats.open(chat.value.id);
  activeView.value = "agent";
}

function showChat() {
  activeView.value = "agent";
  isCloning.value = false;
  showsWorktrees.value = false;
}

/** A reply that ends meanwhile gets no mark, because the user sees it. */
const isInFront = shallowRef(document.hasFocus());
const lookAgain = () => (isInFront.value = document.hasFocus());
onMounted(() => ["focus", "blur"].forEach((name) => window.addEventListener(name, lookAgain)));
onBeforeUnmount(() => ["focus", "blur"].forEach((name) => window.removeEventListener(name, lookAgain)));
watchEffect(() => {
  chats.seenId = isInFront.value && activeView.value === "agent" ? (chat.value?.id ?? null) : null;
});

void onNotificationOpened(async (id) => {
  const clicked = chats.allChats().find((chat) => chat.id === id);
  if (!clicked) return;
  await projects.open(clicked.project);
  if (openPath.value !== clicked.project) return; // The project says why.
  chats.open(clicked.id);
  showChat();
});

/** Some views belong to no project. The other views show the one that is open. */
function showProject() {
  if (isOwnView(activeView.value)) activeView.value = "agent";
}

// At once, because the page would stay above the view that slides in.
const { isShown: showsWeb } = storeToRefs(useWebStore());
watchEffect(() => (showsWeb.value = activeView.value === "web"));

// These can be asked for from any view.
const { isAdding } = storeToRefs(useAgentsStore());
const terminals = useTerminalsStore();
const taskTerminals = useTaskTerminalsStore();
const { requested, shows } = storeToRefs(terminals);
provide(RUN_COMMAND, terminals.request);
watch(isAdding, (isAdding) => isAdding && (activeView.value = "settings"));
watch(shows, () => (activeView.value = "terminal"));
watch(requested, (command) => command !== null && (activeView.value = "terminal"));

/** Shows a background task of the open chat in the terminal view. */
async function openTask(key: string) {
  // First, because the view opens a shell when it finds nothing to show.
  await taskTerminals.show(key);
  activeView.value = "terminal";
}

async function findFile() {
  activeView.value = "editor";
  isSearching.value = false;
  shell.value?.showRight();
  await nextTick(); // A hidden tree cannot take the focus.
  tree.value?.focusSearch();
}

function handleShortcut(event: KeyboardEvent) {
  if (!hasMainModifier(event) || event.altKey) return;
  if (event.code === "KeyP" && !event.shiftKey) void findFile();
  // In a terminal of Windows and Linux, these keys look in its output.
  else if (event.code === "KeyF" && event.shiftKey && (isMac || activeView.value !== "terminal")) void searchProject();
  else return;
  event.preventDefault();
  event.stopPropagation();
}

// Before the editor and the terminal, which have their own use for these keys.
onMounted(() => window.addEventListener("keydown", handleShortcut, { capture: true }));
onBeforeUnmount(() => window.removeEventListener("keydown", handleShortcut, { capture: true }));
</script>

<template>
  <SplashScreen />
  <LeaveQuestion />
  <AppShell ref="shell" v-model:active-view="activeView" :has-right="!isOwnView(activeView)">
    <template #left-header>
      <span class="brand">KrakenCode</span>
    </template>

    <template #left>
      <ProjectList @chat="showChat" @project="showProject" />
    </template>

    <ViewStage :view="activeView">
      <template v-if="activeView === 'agent'">
        <CloneRepository v-if="isCloning" @close="isCloning = false" />
        <WorktreesPage
          v-else-if="showsWorktrees && openPath"
          :key="openPath"
          :project="openPath"
          @close="showsWorktrees = false"
        />
        <ChatView
          v-else-if="chat"
          :key="chat.id"
          :chat="chat"
          :actions="chatActions"
          :find-mentions="findMentions"
          :read-mention="readMention"
          @open-usage="activeView = 'usage'"
          @open-changes="activeView = 'changes'"
          @open-task="openTask"
        >
          <template #empty>
            <WelcomeBanner />
          </template>
        </ChatView>
        <div v-else class="empty-agent">
          <WelcomeBanner />
        </div>
      </template>
      <EditorView v-else-if="activeView === 'editor'" ref="editor" />
      <ChangesView
        v-else-if="activeView === 'changes'"
        :agent="chat?.setup.agent"
        @open="openFile"
        @send="addToMessage(commentsAsContent($event))"
      />
      <DiagramView v-else-if="activeView === 'graph'" />
      <TerminalView v-else-if="activeView === 'terminal'" :key="folder ?? ''" />
      <WebView v-else-if="activeView === 'web'" @manage="activeView = 'settings'" />
      <GithubView v-else-if="activeView === 'github'" @chat="showChat" />
      <UsageView v-else-if="activeView === 'usage'" />
      <ToolboxView v-else-if="activeView === 'toolbox'" @open="openFile" />
      <SettingsView v-else />
    </ViewStage>

    <!-- What belongs to the view in the center: notes, files or open sessions. -->
    <template #right>
      <!-- Stays in place, so that its open folders do too. -->
      <FileTree
        v-show="activeView === 'editor' && !isSearching"
        ref="tree"
        :active-path="activePath"
        @search="searchProject"
        @open="openFile"
        @renamed="handleRename"
        @removed="handleRemoval"
      />
      <!-- Keeps its results while other views are open. -->
      <ProjectSearch
        v-if="folder"
        v-show="activeView === 'editor' && isSearching"
        ref="search"
        @open="openFile"
        @close="isSearching = false"
      />
      <div v-if="activeView === 'agent' && openPath" class="beside-chat">
        <BrowserPreview
          v-if="chat?.browser && !chats.isBrowserShown"
          :port="chat.browser"
          @open="chats.isBrowserShown = true"
          @gone="chat.browser = undefined"
        />
        <Scratchpad :key="openPath" class="scratchpad" :project="openPath" />
      </div>
      <ChangedFiles v-else-if="activeView === 'changes'" :agent="chat?.setup.agent" @ask="addToMessage([$event])" />
      <TerminalSessions v-else-if="activeView === 'terminal'" />
      <WebPages v-else-if="activeView === 'web'" />
      <DrawingSessions v-else-if="activeView === 'graph'" />
    </template>
  </AppShell>
</template>

<style scoped>
.beside-chat {
  display: flex;
  flex-direction: column;
  height: 100%;
}

.beside-chat .scratchpad {
  flex: 1;
  min-height: 0;
}

.brand {
  font-size: var(--text-small);
  font-weight: 600;
  white-space: nowrap;
  pointer-events: none; /* Lets the title bar behind it drag the window. */
}

.empty-agent {
  display: grid;
  place-content: center;
  height: 100%;
  padding: var(--space-6);
}
</style>
