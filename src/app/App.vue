<script setup lang="ts">
import { storeToRefs } from "pinia";
import {
  computed,
  defineAsyncComponent,
  onBeforeUnmount,
  onMounted,
  provide,
  shallowRef,
  useTemplateRef,
  watch,
  watchEffect,
} from "vue";
import { useChangesStore } from "../features/changes/changes-store";
import { useAgentsStore } from "../features/chat/agents/agents-store";
import { attachmentFromFile } from "../features/chat/attachments";
import { OPEN_CHAT } from "../features/chat/chat-links";
import { useAutoArchiveStore } from "../features/chat/auto-archive-store";
import { useChatSpaceStore } from "../features/chat/chat-space-store";
import { useChatsStore } from "../features/chat/chats-store";
import WorktreesPage from "../features/chat/WorktreesPage.vue";
import { useWorktreesStore } from "../features/chat/worktrees-store";
import { useDraftStore } from "../features/chat/composer/draft-store";
import type { UserMessage } from "../features/chat/conversation";
import HelloPage from "../features/hello/HelloPage.vue";
import { useHelloStore } from "../features/hello/hello-store";
import { useDevicesStore } from "../features/devices/devices-store";
import { useOpenFilesStore } from "../features/editor/open-files-store";
import { useItemsStore } from "../features/github/items-store";
import LinkCard from "../features/github/LinkCard.vue";
import { useLinksStore } from "../features/github/links-store";
import { usePublishStore } from "../features/git/publish-store";
import CloneRepository from "../features/project/CloneRepository.vue";
import NewProject from "../features/project/NewProject.vue";
import PetCat from "../features/pet/PetCat.vue";
import type { Match } from "../features/project/api";
import { useProjectStore } from "../features/project/project-store";
import { useTaskTerminalsStore } from "../features/terminal/task-terminals-store";
import { useTerminalsStore } from "../features/terminal/terminals-store";
import { useVoiceStore } from "../features/voice/voice-store";
import { useWebStore } from "../features/web/web-store";
import { onNotificationOpened } from "../lib/notify";
import { hasMainModifier, isMac } from "../lib/platform";
import { reportEvent, setReports, watchReports } from "../lib/reports";
import { useSettingsStore } from "../lib/settings";
import { isBeside } from "../ui/beside";
import WelcomeBanner from "../ui/WelcomeBanner.vue";
import { commentsAsContent, findMentions, readMention, useChatActions } from "./chat-context";
import { setUpAgentTools } from "./agent-tools";
import MoveChat from "./MoveChat.vue";
import CatPerch from "../features/pet/CatPerch.vue";
import ProjectList from "./ProjectList.vue";
import { GITHUB_HELP } from "../ui/markdown/github-links";
import { OPEN_LOCAL, splitAddress } from "../ui/markdown/local-links";
import { RUN_COMMAND } from "../ui/markdown/run-command";
import LeaveQuestion from "./LeaveQuestion.vue";
import { useSidebarStore } from "./sidebar-store";
import SplashScreen from "./SplashScreen.vue";
import ArchiveView from "./ArchiveView.vue";
import AppShell from "./shell/AppShell.vue";
import SideApps from "./side/SideApps.vue";
import { useSpacesStore } from "./side/spaces-store";
import CloseTerminal from "../features/terminal/CloseTerminal.vue";
import { useSettingsPageStore, type PageId } from "../features/settings/settings-page-store";
import ViewStage from "./ViewStage.vue";
import { watchFreezes } from "../features/usage/freezes";
import { useUpdatesStore } from "../features/updates/updates-store";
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
const GithubView = defineAsyncComponent(() => import("../features/github/GithubView.vue"));

const activeView = shallowRef<ViewId>("agent");
const chatActions = useChatActions(activeView);
setUpAgentTools(activeView);
useUpdatesStore().watchForUpdates();

const shell = useTemplateRef("shell");
const sideApps = useTemplateRef("sideApps");
const projects = useProjectStore();
const { openPath, folder, isBeginning, isCloning } = storeToRefs(projects);
// These pages belong to the Agent view. A clone goes on in the sidebar.
watch(activeView, (view) => {
  if (view !== "agent") isBeginning.value = isCloning.value = false;
});
const side = useSpacesStore();
watch(activeView, (view) => (side.area = view), { immediate: true, flush: "sync" });
watch(
  () => side.opened,
  () => shell.value?.showRight(),
);
const chats = useChatsStore();
const { active: chat } = storeToRefs(chats);
useChatSpaceStore().sweepNowAndThen();
useAutoArchiveStore().checkNowAndThen();
watchFreezes();
const hello = useHelloStore();
/** A page above it would hide it. */
const isSplashGone = shallowRef(false);
void hello.load();
const { cat, sizesSidebarPerChat } = storeToRefs(useSettingsStore());
// Reports for improvements: only what the user leaves on goes out. Never code, chats or projects.
// Nothing before the first page has told about them.
const settings = useSettingsStore();
watchReports();
watch(
  () =>
    [settings.sendUsage, settings.sendCrashReports, settings.sendPerformanceReports].map(
      (isOn) => hello.isGreeted && isOn,
    ),
  ([usage, crash, performance]) => setReports(usage, crash, performance),
  { immediate: true },
);
watch(
  () => hello.isGreeted,
  (isGreeted) => isGreeted && reportEvent("app_open", { view: activeView.value }),
  { immediate: true },
);
watch(activeView, (view) => reportEvent("view_open", { view }));
const catMood = computed(() => {
  if (!chat.value) return "rests";
  return chats.isWaiting(chat.value) ? "asks" : chat.value.isWorking ? "works" : "rests";
});
const drafts = useDraftStore();
const sidebar = useSidebarStore();
const openFiles = useOpenFilesStore();
const { isOpen: showsWorktrees } = storeToRefs(useWorktreesStore());
const { open } = openFiles;

/** A pull request or an issue that a chat names opens beside it. Of another project, the browser shows it. */
provide(GITHUB_HELP, {
  card: LinkCard,
  open: async (link) => {
    const found = await useLinksStore()
      .read(link)
      .catch((reason) => void console.warn("GitHub did not tell about a link, so the browser opens it.", reason));
    if (!found || found.project !== openPath.value) return false;
    const { project, details } = found;
    const app = details.kind === "issue" ? "issues" : "pulls";
    const known = side.spaces.find((space) => space.app === app);
    useItemsStore().wanted = { ...details, project };
    if (known) side.front = known.id;
    else await side.open(app);
    shell.value?.showRight();
    return true;
  },
});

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

function searchProject() {
  const text = editor.value?.selectedText();
  activeView.value = "editor";
  shell.value?.showRight();
  void sideApps.value?.searchProject(text);
}

/** Puts something in the message box of the open chat. The user sends it. */
function addToMessage(content: UserMessage["content"]) {
  if (!chat.value) return;
  drafts.append(chat.value.id, content);
  chats.open(chat.value.id);
  activeView.value = "agent";
}

/** The same for a file, which also needs a chat when the project has none open. */
function attachToMessage(file: File) {
  if (!chat.value && openPath.value) chats.create(openPath.value);
  const id = chat.value?.id;
  if (!id) return; // The project says why.
  const { attachments } = drafts.draftOf(id);
  attachments.value = [...attachments.value, attachmentFromFile(file)];
  chats.open(id);
  activeView.value = "agent";
}

/** The phone of a simulator needs more room than the sidebar has by itself. */
const SIMULATOR_WIDTH = 420;
const devices = useDevicesStore();
watch(
  () => devices.shown?.id,
  (id) => id && shell.value?.widenRight(SIMULATOR_WIDTH),
);

function showChat() {
  activeView.value = "agent";
  isBeginning.value = isCloning.value = false;
  showsWorktrees.value = false;
  sidebar.moving = null;
}

/** Not the open one, because its project opens another chat as soon as it has left. */
const moving = computed(() => (sidebar.moving ? chats.chatOf(sidebar.moving) : null));

/** The chat is in another project now, so that one opens. */
async function showMoved(id: string, project: string) {
  // The list would not show it any more.
  if (sidebar.project) sidebar.project = project;
  await projects.open(project);
  if (openPath.value !== project) return; // The project says why.
  const problem = chats.error;
  chats.open(id);
  chats.error = problem;
  showChat();
}

function showNew(project: string) {
  // The list would not show it.
  if (sidebar.project) sidebar.project = project;
  if (openPath.value === project) chats.create(project); // Else the project says why.
  showChat();
}

function showOpened(project: string) {
  if (sidebar.project) sidebar.project = project;
  showChat();
}

/** A reply that ends meanwhile gets no mark, because the user sees it. */
const isInFront = shallowRef(document.hasFocus());
const lookAgain = () => (isInFront.value = document.hasFocus());
onMounted(() => ["focus", "blur"].forEach((name) => window.addEventListener(name, lookAgain)));
onBeforeUnmount(() => ["focus", "blur"].forEach((name) => window.removeEventListener(name, lookAgain)));
watchEffect(() => {
  const inCenter = activeView.value === "agent" ? chat.value?.id : undefined;
  const beside = side.shown?.app === "chat" ? side.shown.target : undefined;
  chats.seenIds = isInFront.value ? [inCenter, beside].filter((id) => id != null) : [];
});

/** Opens a chat, also one of another project or one that was archived. */
async function openSession(id: string | null) {
  if (!id) return;
  const clicked = chats.chatOf(id);
  if (!clicked || clicked.side) {
    chats.error = "This chat is no longer there.";
    return;
  }
  const place = projects.places.find(({ path }) => path === clicked.project);
  if (!place || place.isMissing) {
    chats.error = "This chat is no longer there.";
    return;
  }
  await projects.open(clicked.project);
  if (openPath.value !== clicked.project) {
    chats.error = projects.error ?? "This chat could not be opened.";
    return;
  }
  chats.open(clicked.id);
  showChat();
}
provide(OPEN_CHAT, openSession);
void onNotificationOpened(openSession);

/** Some views belong to no project. The other views show the one that is open. */
function showProject() {
  if (isOwnView(activeView.value)) activeView.value = "agent";
}

// At once, because the page would stay above the view that slides in.
const { isShown: showsWeb } = storeToRefs(useWebStore());
watchEffect(() => (showsWeb.value = activeView.value === "web"));

const { isShown: showsChanges } = storeToRefs(useChangesStore());
watchEffect(() => (showsChanges.value = activeView.value === "changes" || side.shownApp === "changes"));
// It has a page of its own, which needs the room.
const { isProposing } = storeToRefs(usePublishStore());
watch(isProposing, (isProposing) => isProposing && (activeView.value = "changes"));

function showSettings(page: PageId) {
  useSettingsPageStore().page = page;
  activeView.value = "settings";
}

// These can be asked for from any view.
const { isSettingUp } = storeToRefs(useVoiceStore());
watch(isSettingUp, (isSettingUp) => isSettingUp && showSettings("voice"));
const { isAdding } = storeToRefs(useAgentsStore());
const terminals = useTerminalsStore();
const taskTerminals = useTaskTerminalsStore();
const { requested, shows } = storeToRefs(terminals);
provide(RUN_COMMAND, terminals.request);
watch(isAdding, (isAdding) => isAdding && showSettings("agents"));
watch(shows, () => (activeView.value = "terminal"));
watch(requested, (command) => command !== null && (activeView.value = "terminal"));

/** Shows a background task of a chat in the terminal view. Without one, it is the open chat. */
async function openTask(key: string, id?: string) {
  // First, because the view opens a shell when it finds nothing to show.
  await taskTerminals.show(key, id ? chats.chatOf(id) : chat.value);
  activeView.value = "terminal";
}

function findFile() {
  activeView.value = "editor";
  shell.value?.showRight();
  void sideApps.value?.findFile();
}

/** Starts in the scratchpad or the chat that the user is in, from any view, or ends what records now. */
function speak(event: KeyboardEvent) {
  const voice = useVoiceStore();
  if (event.repeat || document.querySelector("dialog[open]")) return;
  if (voice.recording) return voice.stop();
  const notes = (event.target as Element).closest<HTMLElement>("[data-dictation]")?.dataset.dictation;
  if (notes) return void voice.start(notes);
  const beside = isBeside(event.target as Element) && side.shown?.app === "chat" ? side.shown.target : undefined;
  const id = beside ?? chat.value?.id;
  if (!id) return showChat();
  // Without a key, it opens the settings.
  if (!beside && voice.hasKey) showChat();
  void voice.start(id);
}

/** Also opens the sidebar, when it is closed. */
function listApps() {
  if (document.querySelector("dialog[open]")) return;
  shell.value?.showRight();
  sideApps.value?.toggleList();
}

const SIDE_STEPS: Record<string, number> = { ArrowLeft: -1, ArrowRight: 1 };

function handleShortcut(event: KeyboardEvent) {
  if (!hasMainModifier(event)) return;
  if (event.altKey) {
    if (event.shiftKey || !(event.code in SIDE_STEPS) || !side.isShown) return;
    side.step(SIDE_STEPS[event.code]);
  } else if (event.code === "KeyP" && !event.shiftKey) findFile();
  else if (event.code === "KeyD" && event.shiftKey) speak(event);
  // With Shift outside of a Mac, because Ctrl alone belongs to the programs in a terminal.
  else if (event.code === "KeyJ" && event.shiftKey !== isMac) listApps();
  // In a terminal of Windows and Linux, these keys look in its output.
  else if (event.code === "KeyF" && event.shiftKey && (isMac || activeView.value !== "terminal")) searchProject();
  else return;
  event.preventDefault();
  event.stopPropagation();
}

// Before the editor and the terminal, which have their own use for these keys.
onMounted(() => window.addEventListener("keydown", handleShortcut, { capture: true }));
onBeforeUnmount(() => window.removeEventListener("keydown", handleShortcut, { capture: true }));
</script>

<template>
  <SplashScreen @gone="isSplashGone = true" />
  <HelloPage v-if="hello.isAsking && isSplashGone" />
  <LeaveQuestion />
  <CloseTerminal />
  <PetCat v-if="cat" :mood="catMood" :chat="chat?.id" :view="activeView" />
  <AppShell
    ref="shell"
    v-model:active-view="activeView"
    :chat="chat?.id"
    :sizes-per-chat="sizesSidebarPerChat"
    @open-chat="openSession"
  >
    <template #left-header="{ isOpen }">
      <span class="brand">KrakenCode</span>
      <CatPerch v-if="isOpen" class="drag" place="name" />
    </template>

    <template #left="{ isOpen }">
      <ProjectList :is-open="isOpen" @chat="showChat" @project="showProject" />
    </template>

    <ViewStage :view="activeView">
      <template v-if="activeView === 'agent'">
        <NewProject
          v-if="isBeginning"
          data-glide="center"
          @close="isBeginning = false"
          @made="showNew"
          @opened="showOpened"
        />
        <CloneRepository v-else-if="isCloning" data-glide="center" @close="isCloning = false" />
        <WorktreesPage
          v-else-if="showsWorktrees && openPath"
          :key="openPath"
          :project="openPath"
          data-glide="center"
          @close="showsWorktrees = false"
        />
        <MoveChat
          v-else-if="moving"
          :key="moving.id"
          :chat="moving"
          data-glide="center"
          @close="sidebar.moving = null"
          @moved="showMoved(moving.id, $event)"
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
          @open-task="openTask($event)"
          @open-browser="side.showAgentBrowser(chat.id)"
        >
          <template #empty>
            <WelcomeBanner />
          </template>
        </ChatView>
        <div v-else class="empty-agent" data-glide="center">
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
      <WebView v-else-if="activeView === 'web'" @manage="showSettings('web')" @chat="openSession" />
      <GithubView v-else-if="activeView === 'github'" data-glide="center" @chat="showChat" />
      <UsageView v-else-if="activeView === 'usage'" data-glide="center" @chat="openSession" />
      <ToolboxView v-else-if="activeView === 'toolbox'" data-glide="center" @open="openFile" />
      <ArchiveView
        v-else-if="activeView === 'archive'"
        data-glide="center"
        @chat="showChat"
        @settings="showSettings('chats')"
      />
      <SettingsView v-else />
    </ViewStage>

    <template #right="{ isOpen }">
      <SideApps
        ref="sideApps"
        :is-open="isOpen"
        :chat-actions="chatActions"
        @file="openFile"
        @view="activeView = $event"
        @message="addToMessage"
        @chat="showChat"
        @task="openTask"
        @attach="attachToMessage"
      />
    </template>
  </AppShell>
</template>

<style scoped>
.brand {
  font-size: var(--text-small);
  font-weight: 600;
  white-space: nowrap;
  pointer-events: none; /* Lets the title bar behind it drag the window. */
}

.drag {
  pointer-events: none;
}

.empty-agent {
  display: grid;
  place-content: center;
  height: 100%;
  padding: var(--space-6);
}
</style>
