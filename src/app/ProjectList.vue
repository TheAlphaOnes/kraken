<script setup lang="ts">
import { storeToRefs } from "pinia";
import { computed, inject, nextTick, onScopeDispose, shallowReactive, shallowRef, useTemplateRef, watch } from "vue";
import {
  Activity,
  Archive,
  CheckCircle,
  FolderConnection,
  Hierarchy,
  ChatPlus,
  ChatRoundLine,
  Check,
  ChevronDown,
  ChevronRight,
  Clock,
  Folder,
  FolderAdd,
  FolderOpen,
  FolderMove,
  Layers,
  Github,
  History,
  Magnifier,
  MinusCircle,
  MoreH,
  Pen,
  Pin,
  SidebarRight,
  StopCircle,
  Trash2,
  TriangleWarning,
  Users,
  X,
} from "reicon-vue";
import { dayGroup, shortAge } from "../lib/age";
import AgentLogo from "../features/chat/AgentLogo.vue";
import BrailleLoader from "../features/chat/BrailleLoader.vue";
import { useAgentsStore } from "../features/chat/agents/agents-store";
import { useAutoArchiveStore } from "../features/chat/auto-archive-store";
import { useChatDropStore } from "../features/chat/chat-drop-store";
import { useChatsStore, type Chat } from "../features/chat/chats-store";
import { useWorktreesStore } from "../features/chat/worktrees-store";
import { replyAtWork, rhythmOf, type Rhythm, type Subagent } from "../features/chat/conversation";
import CatPerch from "../features/pet/CatPerch.vue";
import { projectApi, type CloneSnapshot, type CloneStage, type Match, type ProjectInfo } from "../features/project/api";
import { useCloneStore } from "../features/project/clone-store";
import { searchChats } from "../features/project/kraken-api";
import { baseName, useProjectStore } from "../features/project/project-store";
import { useTerminalsStore } from "../features/terminal/terminals-store";
import { useWebStore } from "../features/web/web-store";
import Button from "../ui/Button.vue";
import ConfirmDialog from "../ui/ConfirmDialog.vue";
import ContextMenu, { type MenuItem } from "../ui/ContextMenu.vue";
import IconButton from "../ui/IconButton.vue";
import { PANEL_HOST } from "../ui/panel-host";
import { canTag, tagOf } from "./chat-context";
import SessionNow from "./SessionNow.vue";
import { useSidebarStore } from "./sidebar-store";
import { useDraggedRows } from "./use-dragged-rows";

/** The left sidebar is open. */
const { isOpen } = defineProps<{ isOpen: boolean }>();
/** The user wants to see a chat, or the project that is now open. */
const emit = defineEmits<{ chat: []; project: [] }>();

/** Older sessions are behind a button, when there are enough of them to need one. */
const FEW = 8;
const WORTH_HIDING = 4;

/** One letter is in every chat. */
const SHORTEST_TEXT = 2;
/** So that a fast writer does not start a search with each letter. */
const SEARCH_DELAY = 120;
/** The words that were found must be in view, and the list is narrow. */
const LETTERS_BEFORE = 14;

const store = useProjectStore();
const { places, projects, home, openPath, isReady, error } = storeToRefs(store);
const clones = useCloneStore();
const chats = useChatsStore();
const sidebar = useSidebarStore();
const terminals = useTerminalsStore();
const web = useWebStore();
const agents = useAgentsStore();
const worktrees = useWorktreesStore();
const autoArchive = useAutoArchiveStore();

/** Ages are shown in minutes, so this is often enough. */
const now = shallowRef(Date.now());
const clock = window.setInterval(() => (now.value = Date.now()), 30_000);
onScopeDispose(() => window.clearInterval(clock));

/** The model of a chat, or its agent before one was chosen. */
function setupOf(chat: Chat): string {
  return chat.setup.model?.name ?? agents.agentOf(chat.setup).name;
}

function aboutSubagent(chat: Chat, { task, provider, model, effort }: Subagent): string {
  return [task, agents.setupText(provider ?? chat.setup.agent, model, effort)].filter(Boolean).join("\n");
}

const root = useTemplateRef<HTMLElement>("root");
const query = shallowRef("");
const showingAll = shallowRef(false);
const menu = shallowRef<{
  x: number;
  y: number;
  label: string;
  items: MenuItem[];
} | null>(null);
const renaming = shallowRef<{ id: string; title: string } | null>(null);
const removing = shallowRef<
  { type: "project"; project: ProjectInfo } | { type: "chat" | "archive"; chat: Chat } | null
>(null);

// Every session of every project is in the list, so read them all.
watch(
  [places, isReady],
  () => {
    for (const { path, isMissing } of places.value) {
      if (!isMissing) void chats.load(path);
    }
  },
  { immediate: true },
);

const available = computed(() => new Set(places.value.filter(({ isMissing }) => !isMissing).map(({ path }) => path)));

/** The order while the user drags a session, so that an answer does not move the others. */
const heldOrder = shallowRef<string[]>();

const allSessions = computed(() =>
  sidebar.arrange(
    chats.allChats().filter((chat) => available.value.has(chat.project)),
    heldOrder.value,
  ),
);

/** A project whose sessions fill the list, like a folder that opens in place. */
const projectFilter = computed({
  // One that is gone would leave an empty list.
  get: () => (sidebar.project && available.value.has(sidebar.project) ? sidebar.project : null),
  set: (path) => (sidebar.project = path),
});

/** What the user makes is in view, also when the list shows another project. */
function followFilter(path: string) {
  if (projectFilter.value) projectFilter.value = path;
}

const filterName = computed(() => {
  const name = projectFilter.value && projectName(projectFilter.value);
  return name || "Sessions";
});

function chooseFilter(event: MouseEvent) {
  opener = event.currentTarget as HTMLElement;
  const { left, bottom } = opener.getBoundingClientRect();
  const item = (label: string, path: string | null, icon: MenuItem["icon"]): MenuItem => ({
    label,
    icon: projectFilter.value === path ? Check : icon,
    run: () => (projectFilter.value = path),
  });
  const items = places.value
    .filter(({ path }) => available.value.has(path))
    .map(({ name, path, isHome }) => item(name, path, isHome ? ChatRoundLine : Folder));
  menu.value = {
    x: left,
    y: bottom,
    label: "Show the sessions of",
    items: [item("All projects", null, Layers), ...items],
  };
}

function projectName(path: string): string {
  return places.value.find(({ path: known }) => known === path)?.name ?? baseName(path);
}

/** The sessions that were put away, kept out of the main list. */
const archived = computed(() => chats.archivedChats().filter((chat) => available.value.has(chat.project)));

/** Projects with no chats yet, so that a new one is listed at once. */
const emptyProjects = computed(() => {
  const wanted = query.value.trim().toLowerCase();
  return projects.value.filter((project) => {
    if (project.isMissing) return false;
    if (projectFilter.value && project.path !== projectFilter.value) return false;
    if (allSessions.value.some((chat) => chat.project === project.path)) return false;
    if (archived.value.some((chat) => chat.project === project.path)) return false;
    return !wanted || project.name.toLowerCase().includes(wanted);
  });
});

/** The subagents of a session are folded away until the session is tapped. */
const expanded = shallowReactive(new Set<string>());

function toggleSubagents(chat: Chat): void {
  if (expanded.has(chat.id)) expanded.delete(chat.id);
  else expanded.add(chat.id);
}

/** Where the words of the search were said, by the id of the chat. */
const said = shallowRef<ReadonlyMap<string, Match>>(new Map());
let lastSearch = 0;

async function searchMessages(text: string) {
  const mine = ++lastSearch;
  try {
    const found = text.length < SHORTEST_TEXT ? [] : await searchChats([...available.value], text);
    if (mine !== lastSearch) return;
    said.value = new Map(found.map(({ chat, match }) => [chat, match]));
  } catch (reason) {
    if (mine === lastSearch) error.value = String(reason);
  }
}

watch(
  () => query.value.trim(),
  (text, _, onCleanup) => {
    lastSearch++; // What is on its way is about older words.
    if (!text) said.value = new Map();
    const timer = window.setTimeout(() => void searchMessages(text), SEARCH_DELAY);
    onCleanup(() => window.clearTimeout(timer));
  },
);

function shortened(before: string): string {
  const letters = [...before];
  return letters.length > LETTERS_BEFORE ? `…${letters.slice(-LETTERS_BEFORE).join("")}` : before;
}

/** First the chats with the words in their name, then those where they were said. */
function matching(chats: Chat[]): Chat[] {
  const wanted = query.value.trim().toLowerCase();
  const scoped = projectFilter.value ? chats.filter((chat) => chat.project === projectFilter.value) : chats;
  if (!wanted) return scoped;
  const isNamed = (chat: Chat) =>
    chat.title.toLowerCase().includes(wanted) || projectName(chat.project).toLowerCase().includes(wanted);
  return [...scoped.filter(isNamed), ...scoped.filter((chat) => !isNamed(chat) && said.value.has(chat.id))];
}

const sessions = computed(() => matching(allSessions.value));

/** What the user types can be the name of a project, to see only that one. */
const projectMatches = computed(() => {
  const wanted = query.value.trim().toLowerCase();
  if (!wanted || projectFilter.value || places.value.length < 2) return [];
  return places.value.filter(
    ({ name, path, isMissing }) =>
      !isMissing && name.toLowerCase().includes(wanted) && allSessions.value.some((chat) => chat.project === path),
  );
});

function showOnly(path: string) {
  projectFilter.value = path;
  query.value = "";
}

/** The first row that the search shows. */
function takeFirst() {
  if (projectMatches.value[0]) showOnly(projectMatches.value[0].path);
  else if (query.value.trim() && rows.value[0]) void openChat(rows.value[0].chat);
}

/** First what was written, then the project. */
function clearSearch() {
  if (query.value) query.value = "";
  else projectFilter.value = null;
}

const rows = computed(() => {
  const shown = showingAll.value ? sessions.value : sessions.value.slice(0, sessions.value.length - hiddenCount.value);
  let day = "Today";
  return shown.flatMap((chat) => {
    const project = places.value.find(({ path }) => path === chat.project);
    if (!project) return [];
    const before = day;
    if (hasDays.value) day = dayGroup(chat.updatedAt, now.value);
    return [{ chat, project, day: day === before ? "" : day }];
  });
});

/** The newest sessions need no heading, and an order of the user or of a search has no days. */
const hasDays = computed(() => sidebar.order.length === 0 && !query.value.trim());

/** Under each name the same project tells nothing, so the model stands there then. */
const showsProject = computed(
  () => !projectFilter.value && new Set(allSessions.value.map(({ project }) => project)).size > 1,
);

const hiddenCount = computed(() => {
  if (query.value.trim() || showingAll.value) return 0;
  const older = sessions.value.length - FEW;
  return older >= WORTH_HIDING ? older : 0;
});

/** The results of a search have an order of their own. */
const canMove = computed(() => !query.value.trim());

const sessionIds = () => allSessions.value.map(({ id }) => id);

const list = useTemplateRef<HTMLElement>("list");
const chatDrop = useChatDropStore();
/** A session that the pointer took out of the list, to a message box. */
const carried = shallowRef<{ chat: Chat; x: number; y: number } | null>(null);
/** A sidebar that floats would leave with the pointer, and the drag with it. */
const panel = inject(PANEL_HOST, null);
watch(
  () => carried.value !== null,
  (isCarried, _, onCleanup) => {
    if (isCarried && panel) onCleanup(panel.hold());
  },
);

function carryOver(id: string, at: { x: number; y: number } | null) {
  const chat = at && chats.chatOf(id);
  carried.value = chat ? { chat, ...at } : null;
  const view = at && document.elementFromPoint(at.x, at.y)?.closest<HTMLElement>("[data-takes-chats]");
  const target = view && chats.chatOf(view.dataset.takesChats!);
  chatDrop.over = chat && target && canTag(chat, target) ? target.id : null;
}

function dropCarried(id: string) {
  const chat = chats.chatOf(id);
  if (chat && chatDrop.over) chatDrop.dropped = { onto: chatDrop.over, mention: tagOf(chat) };
}

const { dragged, press, rearrange } = useDraggedRows(list, {
  canReorder: () => canMove.value,
  carry: { over: carryOver, drop: dropCarried },
  start: () => (heldOrder.value = sessionIds()),
  end: (move) => {
    if (move) sidebar.place(sessionIds(), move.id, move.side, move.other);
    heldOrder.value = undefined;
  },
});

/** Alt with an arrow moves a session by one, as the pointer does. */
async function moveByKey(event: KeyboardEvent, chat: Chat) {
  const by = event.key === "ArrowUp" ? -1 : event.key === "ArrowDown" ? 1 : 0;
  if (!by || !event.altKey || event.shiftKey || event.ctrlKey || event.metaKey || !canMove.value) return;
  event.preventDefault();
  const button = event.currentTarget as HTMLElement;
  const other = rows.value[rows.value.findIndex((row) => row.chat.id === chat.id) + by];
  if (!other || dragged.value) return;
  await rearrange(() => sidebar.place(sessionIds(), chat.id, by < 0 ? "before" : "after", other.chat.id));
  button.focus(); // An element that moves in the page loses it.
  button.scrollIntoView({ block: "nearest" });
}

const showsSearch = computed(() => projects.value.length > 1 || allSessions.value.length > 1 || query.value);

/** Opens a folder and shows the project that is now open. */
async function chooseProject() {
  await store.choose();
  if (!openPath.value) return;
  followFilter(openPath.value);
  emit("project");
}

async function openChat({ id, project }: Chat) {
  await store.open(project);
  if (openPath.value !== project) return;
  chats.open(id);
  if (query.value && said.value.has(id)) chats.wanted = { chat: id, text: query.value.trim() };
  emit("chat");
}

/** Beside what the center shows, also when that is another project. */
async function openAside({ id, project }: Chat) {
  if (!openPath.value) await store.open(project);
  if (openPath.value) chats.setAside(id);
}

async function branch(chat: Chat) {
  await store.open(chat.project);
  if (openPath.value !== chat.project) return;
  await chats.branch(chat.id);
  emit("chat");
}

async function chooseProjectOf(chat: Chat) {
  await openChat(chat);
  if (chats.active?.id === chat.id) sidebar.moving = chat.id;
}

/** Why a chat cannot move to another project now. */
function staysFor(chat: Chat): string | undefined {
  if (!chats.canMove(chat)) return chat.editing ? "You are editing a message in it" : "Agent is working";
  return chats.runningTasks(chat).length > 0 ? "Stop its background tasks first" : undefined;
}

async function showSubagent(chat: Chat, id: string) {
  await openChat(chat);
  if (chats.active?.id === chat.id) chats.showSubagent(chat, id);
}

async function manageSubagents(chat: Chat) {
  await openChat(chat);
  if (chats.active?.id === chat.id) chats.isManagingSubagents = true;
}

async function createChat(path: string) {
  await store.open(path);
  if (openPath.value !== path) return;
  chats.create(path);
  followFilter(path);
  emit("chat");
}

async function resumeSession(path: string) {
  await createChat(path);
  if (openPath.value === path) chats.isResuming = true;
}

async function showWorktrees(path: string) {
  await store.open(path);
  if (openPath.value !== path) return;
  emit("chat");
  worktrees.isOpen = true;
}

/** A new chat in the project that the list shows, the open one, or the first one there is. Without any, it needs none. */
async function newChat() {
  const current = places.value.find(({ path }) => path === openPath.value);
  const shown = places.value.find(({ path }) => path === projectFilter.value);
  const place = [shown, current, ...projects.value, home.value].find((place) => place && !place.isMissing);
  if (place) await createChat(place.path);
}

async function startRename({ id, title }: Chat) {
  renaming.value = { id, title };
  await nextTick();
  root.value?.querySelector<HTMLInputElement>(".rename")?.select();
}

function finishRename(save: boolean) {
  const change = renaming.value;
  if (!change) return; // Already done. Removing the field also blurs it.
  renaming.value = null;
  if (save && change.title.trim()) void chats.rename(change.id, change.title.trim());
}

/** The words of the question before something goes away. */
const QUESTIONS = {
  chat: { title: "Delete this chat?", confirm: "Delete chat" },
  archive: { title: "Archive this chat?", confirm: "Archive and stop" },
  project: { title: "Remove this project from the list?", confirm: "Remove project" },
};

const tasksText = (count: number) => `${count} background task${count === 1 ? "" : "s"}`;

/** What a chat left running ends with it, so that is asked first. */
function archive(chat: Chat) {
  if (chats.runningTasks(chat).length > 0) removing.value = { type: "archive", chat };
  else void chats.setArchived(chat.id, true);
}

async function confirmRemoval() {
  const target = removing.value;
  removing.value = null;
  if (target?.type === "archive") void chats.setArchived(target.chat.id, true);
  if (target?.type === "chat") {
    const worktree = chats.ownWorktree(target.chat);
    if (worktree) await terminals.closeAll(worktree);
    chats.remove(target.chat.id);
  }
  if (target?.type !== "project") return;
  const { path } = target.project;
  await Promise.all([chats.closeAll(path), terminals.closeAll(path), web.closeAll(path)]);
  await store.remove(path);
}

/** Gets the focus back from its menu. */
let opener: HTMLElement | null = null;

function closeMenu(isCancelled: boolean) {
  menu.value = null;
  if (isCancelled) opener?.focus();
}

function openMenu(event: MouseEvent, label: string, items: MenuItem[]) {
  opener = event.currentTarget as HTMLElement;
  menu.value = { x: event.clientX, y: event.clientY, label, items };
}

function showNewProject() {
  emit("chat");
  store.isBeginning = true;
}

function showClone() {
  emit("chat");
  store.isCloning = true;
}

function cloneLabel(clone: CloneSnapshot): string {
  const found = clone.address.match(/[:/]([^/:]+\/[^/]+?)(?:\.git)?$/);
  return found?.[1] ?? clone.name;
}

const CLONE_STAGES: Record<CloneStage, string> = {
  connecting: "Connecting",
  counting: "Counting objects",
  receiving: "Receiving objects",
  resolving: "Resolving deltas",
  checkout: "Checking out files",
};

function cloneSummary(clone: CloneSnapshot): string {
  if (clone.phase === "running") {
    const parts = [CLONE_STAGES[clone.stage]];
    if (clone.percent !== null) parts.push(`${clone.percent}%`);
    if (clone.stalled) parts.push("Waiting for the server…");
    return parts.join(" · ");
  }
  if (clone.phase === "done") return "Cloned";
  if (clone.phase === "cancelled") return "Cancelled";
  return "Could not clone";
}

function cloneAction(action: Promise<unknown>) {
  action.catch((reason) => (error.value = String(reason)));
}

function addMenu(event: MouseEvent) {
  openMenu(event, "Add a project", [
    {
      label: "Open a folder",
      note: "Code that is already on this computer",
      icon: FolderOpen,
      run: () => void chooseProject(),
    },
    { label: "Clone a repository", note: "Code that is on GitHub or another server", icon: Github, run: showClone },
    {
      label: "Create an empty project",
      note: "A new folder, to start from nothing",
      icon: FolderAdd,
      startsGroup: true,
      run: showNewProject,
    },
  ]);
}

const reveal = (path: string) =>
  projectApi.reveal(path).catch((reason) => {
    error.value = String(reason);
  });

function projectMenu(event: MouseEvent, project: ProjectInfo) {
  const { path, isMissing, isHome } = project;
  const remove = {
    label: "Remove from the list",
    icon: MinusCircle,
    isDanger: true,
    startsGroup: true,
    run: () => (removing.value = { type: "project", project }),
  };
  const use = [
    { label: "New chat", icon: ChatPlus, run: () => void createChat(path) },
    { label: "Resume a session", icon: History, run: () => void resumeSession(path) },
    ...(isHome ? [] : [{ label: "Worktrees", icon: FolderConnection, run: () => void showWorktrees(path) }]),
    { label: "Show in Finder", icon: FolderOpen, run: () => void reveal(path) },
  ];
  openMenu(event, `Actions for ${project.name}`, isMissing ? [remove] : isHome ? use : [...use, remove]);
}

function chatMenu(event: MouseEvent, chat: Chat) {
  // The reply that is written now would be cut off in the copy.
  const copies = chat.isWorking ? [] : [{ label: "Branch", icon: Hierarchy, run: () => void branch(chat) }];
  const finished = chats.listedSubagents(chat).filter(({ status }) => status !== "running");
  const subagentItems: MenuItem[] = [];
  if (chats.subagentsOf(chat).length > 0) {
    subagentItems.push({
      label: "Manage subagents",
      icon: Users,
      startsGroup: true,
      run: () => void manageSubagents(chat),
    });
  }
  if (finished.length > 0) {
    subagentItems.push({
      label: `Clear ${finished.length} finished subagent${finished.length === 1 ? "" : "s"}`,
      icon: X,
      run: () => chats.clearSubagents(chat.id),
    });
  }
  openMenu(event, `Actions for ${chat.title}`, [
    ...(chats.aside.has(chat.id)
      ? []
      : [{ label: "Open in the sidebar", icon: SidebarRight, run: () => void openAside(chat) }]),
    { label: "Rename", icon: Pen, run: () => void startRename(chat) },
    ...copies,
    ...(available.value.size > 1
      ? [
          {
            label: "Move to a project",
            icon: FolderMove,
            reason: staysFor(chat),
            startsGroup: true,
            run: () => void chooseProjectOf(chat),
          },
        ]
      : []),
    ...subagentItems,
    { label: "Archive", icon: Archive, startsGroup: true, run: () => archive(chat) },
    {
      label: "Never archive by itself",
      icon: chat.keptFromArchive ? Check : Pin,
      run: () => void chats.setKeptFromArchive(chat.id, !chat.keptFromArchive),
    },
    ...(canMove.value && sidebar.order.length > 0
      ? [{ label: "Sort all by time", icon: Clock, run: () => void rearrange(sidebar.sortByTime) }]
      : []),
    {
      label: "Delete",
      icon: Trash2,
      isDanger: true,
      startsGroup: true,
      run: () => (removing.value = { type: "chat", chat }),
    },
  ]);
}

/** The same movement as in the chat itself. */
function loaderOf({ messages }: Chat): Rhythm {
  const last = messages[messages.length - 1];
  return last?.role === "agent" ? rhythmOf(last) : "think";
}
</script>

<template>
  <section ref="root" class="projects" aria-label="Sessions">
    <header class="header">
      <h2 class="heading">
        <button v-if="places.length > 1" type="button" class="chooser" aria-haspopup="menu" @click="chooseFilter">
          <span class="name">{{ filterName }}</span>
          <ChevronDown :size="12" aria-hidden="true" />
        </button>
        <template v-else>{{ filterName }}</template>
      </h2>
      <CatPerch v-if="isOpen" place="sessions" />
      <span class="header-actions">
        <IconButton
          v-if="home && projects.length > 0"
          small
          :icon="ChatRoundLine"
          label="New chat without a project"
          @click="createChat(home.path)"
        />
        <IconButton small :icon="ChatPlus" label="New chat" @click="newChat" />
        <IconButton small :icon="FolderAdd" label="Add a project" @click="addMenu" />
      </span>
    </header>

    <label v-if="showsSearch" class="search">
      <Magnifier :size="14" aria-hidden="true" />
      <input
        v-model="query"
        class="field"
        type="text"
        placeholder="Search in chats"
        aria-label="Search sessions, their messages and projects"
        autocomplete="off"
        spellcheck="false"
        @keydown.enter="takeFirst"
        @keydown.esc="clearSearch"
      />
    </label>

    <p v-if="error ?? chats.error" class="note problem" role="alert">
      {{ error ?? chats.error }}
    </p>

    <p v-if="autoArchive.newsText" class="note news" role="status">
      <span>{{ autoArchive.newsText }}</span>
      <button type="button" class="clone-action" @click="autoArchive.undo">Undo</button>
      <IconButton small :icon="X" label="Dismiss" @click="autoArchive.dismiss" />
    </p>

    <ul v-if="clones.clones.length > 0" class="clones" aria-label="Clones">
      <li v-for="clone in clones.clones" :key="clone.id" class="clone-row" :class="clone.phase">
        <button type="button" class="clone-open" :title="clone.destination" @click="showClone">
          <span class="clone-line">
            <BrailleLoader v-if="clone.phase === 'running'" rhythm="work" />
            <TriangleWarning v-else-if="clone.phase === 'failed'" class="clone-failed" :size="14" aria-hidden="true" />
            <CheckCircle v-else-if="clone.phase === 'done'" class="clone-done" :size="14" aria-hidden="true" />
            <X v-else class="clone-cancelled" :size="14" aria-hidden="true" />
            <span class="clone-name">{{ cloneLabel(clone) }}</span>
          </span>
          <span class="clone-state">{{ cloneSummary(clone) }}</span>
        </button>
        <span class="clone-actions">
          <button
            v-if="clone.phase === 'running'"
            type="button"
            class="clone-action"
            @click="cloneAction(clones.cancel(clone.id))"
          >
            Cancel
          </button>
          <button
            v-else-if="clone.phase === 'done'"
            type="button"
            class="clone-action"
            @click="cloneAction(clones.open(clone.id))"
          >
            Open
          </button>
          <button v-else type="button" class="clone-action" @click="cloneAction(clones.retry(clone.id))">Retry</button>
          <IconButton
            v-if="clone.phase !== 'running'"
            small
            :icon="X"
            label="Dismiss"
            @click="cloneAction(clones.discard(clone.id))"
          />
        </span>
        <span v-if="clone.phase === 'running'" class="clone-bar" aria-hidden="true">
          <span
            class="clone-fill"
            data-progress
            :class="{ unknown: clone.percent === null, stalled: clone.stalled }"
            :style="clone.percent !== null ? { width: `${clone.percent}%` } : undefined"
          />
        </span>
      </li>
    </ul>

    <div v-if="isReady && projects.length === 0 && allSessions.length === 0 && !query" class="empty">
      <p>A project is a folder. Its chats, drawings and terminals stay with it. A chat can also do without one.</p>
      <Button variant="primary" @click="chooseProject">Open a folder</Button>
      <Button @click="showNewProject">Create an empty project</Button>
      <Button v-if="home" @click="newChat">New chat without a project</Button>
    </div>
    <div v-else-if="isReady && allSessions.length === 0 && emptyProjects.length === 0 && !query" class="empty">
      <p>No sessions yet.</p>
      <Button @click="newChat">New chat</Button>
    </div>
    <p v-else-if="isReady && rows.length === 0 && emptyProjects.length === 0 && projectFilter && !query" class="note">
      Nothing here yet.
    </p>
    <p v-else-if="rows.length === 0 && emptyProjects.length === 0 && query && projectMatches.length === 0" class="note">
      Nothing matches your search.
    </p>

    <ul ref="list" class="list" :class="{ dragging: dragged }">
      <li v-for="project in emptyProjects" :key="project.path" class="project-item">
        <div
          class="row project-row"
          :class="{ active: project.path === openPath }"
          @contextmenu.prevent="projectMenu($event, project)"
        >
          <button type="button" class="open" :title="project.path" @click="createChat(project.path)">
            <span class="line first">
              <Folder class="logo" :size="14" aria-hidden="true" />
              <span class="title">{{ project.name }}</span>
            </span>
            <span class="line second">
              <span class="project-name">No chats yet</span>
            </span>
          </button>
          <span class="actions">
            <IconButton
              small
              :icon="ChatPlus"
              :label="`New chat in ${project.name}`"
              @click="createChat(project.path)"
            />
            <IconButton
              small
              :icon="MoreH"
              :label="`Actions for ${project.name}`"
              @click="projectMenu($event, project)"
            />
          </span>
        </div>
      </li>
      <li v-for="project in projectMatches" :key="project.path">
        <button type="button" class="row more" :title="project.path" @click="showOnly(project.path)">
          <Folder :size="14" aria-hidden="true" />
          Only {{ project.name }}
        </button>
      </li>
      <template v-for="{ chat, project, day } in rows" :key="chat.id">
        <li v-if="day" class="day" role="presentation">{{ day }}</li>
        <li class="session-item" :class="{ dragged: chat.id === dragged }" :data-row="chat.id">
          <div
            class="row session"
            :class="{ active: chat.project === openPath && chat.id === chats.active?.id && !chats.shownSubagent }"
            @contextmenu.prevent="chatMenu($event, chat)"
          >
            <div v-if="renaming?.id === chat.id" class="open">
              <span class="line">
                <AgentLogo class="logo" :agent="chat.setup.agent" :size="14" />
                <input
                  v-model="renaming.title"
                  class="rename"
                  type="text"
                  :aria-label="`New name for ${chat.title}`"
                  spellcheck="false"
                  @keydown.enter="finishRename(true)"
                  @keydown.esc.stop="finishRename(false)"
                  @blur="finishRename(true)"
                />
              </span>
              <span class="line second"
                ><span class="project-name">{{ project.name }}</span></span
              >
            </div>
            <template v-else>
              <button
                type="button"
                class="open"
                :title="`${chat.title}\n${setupOf(chat)}`"
                :aria-current="chat.id === chats.active?.id ? 'true' : undefined"
                :aria-keyshortcuts="canMove ? 'Alt+ArrowUp Alt+ArrowDown' : undefined"
                @pointerdown="press($event, chat.id)"
                @keydown="moveByKey($event, chat)"
                @click="
                  openChat(chat);
                  toggleSubagents(chat);
                "
                @dblclick="startRename(chat)"
              >
                <span class="line first">
                  <AgentLogo class="logo" :agent="chat.setup.agent" :size="14" />
                  <span class="title">{{ chat.isNaming ? "Finding a name…" : chat.title }}</span>
                  <span class="state">
                    <span v-if="chats.isWaiting(chat)" class="waiting">Needs you</span>
                    <span v-else-if="chat.isWorking" class="working" role="img" aria-label="Working">
                      <BrailleLoader :rhythm="loaderOf(chat)" />
                    </span>
                    <template v-else>
                      <!-- Still, because the agent itself does not work. -->
                      <Activity
                        v-if="chats.runningTasks(chat).length > 0"
                        class="left-running"
                        :size="12"
                        :aria-label="`${tasksText(chats.runningTasks(chat).length)} running`"
                      />
                      <Activity
                        v-else-if="chats.isActive(chat)"
                        class="left-running"
                        :size="12"
                        aria-label="Subagents still work"
                      />
                      <span
                        v-if="chat.unseen"
                        class="unseen"
                        :class="chat.unseen"
                        role="img"
                        :aria-label="chat.unseen === 'done' ? 'Done, not seen yet' : 'Could not finish'"
                      />
                      <span class="age">{{ shortAge(chat.updatedAt, now) }}</span>
                    </template>
                  </span>
                </span>
                <span class="line second">
                  <Hierarchy
                    v-if="chat.branchOf"
                    class="branch-mark"
                    :size="12"
                    :aria-label="`Branched from ${chat.branchOf}`"
                  />
                  <SessionNow v-if="replyAtWork(chat.messages)" class="project-name live" :messages="chat.messages" />
                  <span v-else-if="!showsProject" class="project-name">{{ setupOf(chat) }}</span>
                  <span
                    v-else
                    class="project-name"
                    :title="`Show only ${project.name}`"
                    @click.stop="projectFilter = chat.project"
                    @contextmenu.prevent.stop="projectMenu($event, project)"
                    @dblclick.stop
                  >
                    {{ project.name }}
                  </span>
                  <span v-if="chats.listedSubagents(chat).length > 0" class="fold" aria-hidden="true">
                    <ChevronDown v-if="expanded.has(chat.id)" :size="12" />
                    <ChevronRight v-else :size="12" />
                  </span>
                </span>
                <span v-if="query && said.get(chat.id)" class="line second said">
                  <span class="project-name"
                    >{{ shortened(said.get(chat.id)!.before) }}<mark class="found">{{ said.get(chat.id)!.found }}</mark
                    >{{ said.get(chat.id)!.after }}</span
                  >
                </span>
              </button>
              <span class="actions">
                <IconButton small :icon="Archive" label="Archive" @click="archive(chat)" />
                <IconButton small :icon="MoreH" :label="`Actions for ${chat.title}`" @click="chatMenu($event, chat)" />
              </span>
            </template>
          </div>
          <ul
            v-if="expanded.has(chat.id) && chats.listedSubagents(chat).length > 0"
            class="subagents"
            :aria-label="`Subagents of ${chat.title}`"
          >
            <li v-for="subagent in chats.listedSubagents(chat)" :key="subagent.id" class="branch">
              <button
                type="button"
                class="row subagent"
                :class="{ active: chat.id === chats.active?.id && subagent.id === chats.shownSubagent }"
                :title="aboutSubagent(chat, subagent)"
                @click="showSubagent(chat, subagent.id)"
              >
                <AgentLogo class="logo" :agent="subagent.provider ?? chat.setup.agent" :size="12" />
                <span class="name">{{ subagent.task }}</span>
                <span v-if="subagent.status === 'running'" class="working" role="img" aria-label="Working">
                  <BrailleLoader rhythm="swim" />
                </span>
                <TriangleWarning
                  v-else-if="subagent.status === 'failed'"
                  class="failed"
                  :size="12"
                  aria-label="Failed"
                />
              </button>
              <span class="actions">
                <IconButton
                  v-if="subagent.status === 'running'"
                  small
                  :icon="StopCircle"
                  :label="`Stop “${subagent.task}”`"
                  @click="chats.stopSubagent(chat.id, subagent.id)"
                />
                <IconButton
                  v-else
                  small
                  :icon="X"
                  :label="`Clear “${subagent.task}” from the list`"
                  @click="chats.clearSubagents(chat.id, [subagent.id])"
                />
              </span>
            </li>
          </ul>
        </li>
      </template>
      <li v-if="hiddenCount > 0" class="more-item">
        <button type="button" class="row more" @click="showingAll = true">
          <ChevronDown :size="14" aria-hidden="true" />
          {{ hiddenCount }} {{ sidebar.order.length > 0 ? "more" : "older" }} sessions
        </button>
      </li>
    </ul>

    <Teleport to="body">
      <span
        v-if="carried"
        class="carried"
        :class="{ welcome: chatDrop.over }"
        :style="{ transform: `translate(${carried.x + 12}px, ${carried.y + 12}px)` }"
        aria-hidden="true"
      >
        <AgentLogo :agent="carried.chat.setup.agent" :size="14" />
        <span class="title">{{ carried.chat.title }}</span>
      </span>
    </Teleport>
    <ContextMenu v-if="menu" v-bind="menu" @close="closeMenu" />
    <ConfirmDialog
      v-if="removing"
      :title="QUESTIONS[removing.type].title"
      :confirm-label="QUESTIONS[removing.type].confirm"
      :is-danger="removing.type === 'chat'"
      @confirm="confirmRemoval"
      @cancel="removing = null"
    >
      <template v-if="removing.type === 'chat'">
        <strong>{{ removing.chat.title }}</strong> goes to the Trash.
        <template v-if="chats.ownWorktree(removing.chat)">
          Its worktree is removed too, unless it has changes that are not committed. Then you find it under “Worktrees”
          in the menu of the project. The branch stays.
        </template>
        <template v-if="chats.runningTasks(removing.chat).length > 0">
          It stops {{ tasksText(chats.runningTasks(removing.chat).length) }}.
        </template>
      </template>
      <template v-else-if="removing.type === 'project'">
        The folder of <strong>{{ removing.project.name }}</strong> stays as it is. Its terminals close and its agents
        stop. The chats and drawings are there again when you open the folder again.
      </template>
      <template v-else>
        <strong>{{ removing.chat.title }}</strong> still has
        {{ tasksText(chats.runningTasks(removing.chat).length) }} running. Archiving stops what runs. The chat stays as
        it is.
      </template>
    </ConfirmDialog>
  </section>
</template>

<style scoped>
.projects {
  /* Buttons the size of a row, which is the smallest they can be hit at. */
  --control-size: 28px;
  --hit-target: 28px;
  --inset: 10px;

  display: flex;
  flex-direction: column;
  gap: var(--space-1);
  padding: var(--space-2);
}

.news {
  display: flex;
  align-items: center;
  gap: var(--space-1);
}

.news > span {
  flex: 1;
  min-width: 0;
}

.header,
.search {
  display: flex;
  flex: none;
  align-items: center;
  height: var(--control-size);
  font-size: var(--text-small);
}

.header {
  justify-content: space-between;
  padding-left: var(--inset);
}

.header-actions {
  display: flex;
  flex: none;
  align-items: center;
  gap: 2px;
}

.heading {
  min-width: 0;
  margin: 0;
  color: var(--text-tertiary);
  font-size: 12px;
  font-weight: 500;
}

/* Its words stand where the heading without a button has them. */
.chooser {
  display: flex;
  align-items: center;
  gap: var(--space-1);
  max-width: calc(100% + 6px);
  height: 24px;
  margin-left: -6px;
  padding: 0 6px;
  border: 0;
  border-radius: var(--radius-small);
  background: none;
  color: inherit;
  font: inherit;
}

/* As wide as its words, so that the arrow stands next to them. */
.chooser .name {
  flex: 0 1 auto;
}

.chooser:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.search {
  gap: var(--space-2);
  margin-bottom: var(--space-2);
  padding-inline: var(--inset);
  border-radius: var(--radius-small);
  color: var(--text-secondary);
}

.search:focus-within {
  background: var(--bg-hover);
}

.field,
.rename {
  flex: 1;
  min-width: 0;
  padding: 0;
  border: 0;
  outline: none;
  background: none;
  color: var(--text-primary);
  font: inherit;
}

.field::placeholder {
  color: var(--text-tertiary);
}

.list,
.subagents {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  margin: 0;
  padding: 0;
  list-style: none;
}

.list {
  gap: 2px;
}

.session-item {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: var(--space-1);
  min-width: 0;
}

/* It lies above the others while the user drags it, so nothing may show through. */
.session-item.dragged {
  position: relative;
  z-index: 1;
  border-radius: var(--radius-medium);
  background: var(--bg-raised);
}

/* At the pointer, because the list cuts off what leaves it. Faint until a message box takes it. */
.carried {
  position: fixed;
  top: 0;
  left: 0;
  z-index: 100;
  display: flex;
  align-items: center;
  gap: var(--space-2);
  max-width: 240px;
  padding: var(--space-1) var(--space-2);
  border-radius: var(--radius-medium);
  background: var(--bg-raised);
  box-shadow: var(--shadow-overlay);
  opacity: 0.7;
  pointer-events: none;
  transition: opacity var(--duration-fast) var(--ease-out);
}

.carried.welcome {
  opacity: 1;
}

.carried.welcome .title {
  color: var(--text-primary);
}

.list.dragging,
.list.dragging * {
  cursor: grabbing;
}

/* The pointer passes over the others without choosing them. */
.list.dragging .session-item {
  pointer-events: none;
}

/* Rows */

.row {
  position: relative;
  display: flex;
  align-items: center;
  min-width: 0;
  border-radius: var(--radius-medium);
  color: var(--text-secondary);
  transition:
    color var(--duration-fast) var(--ease-out),
    background-color var(--duration-fast) var(--ease-out);
}

.row:hover {
  background: var(--bg-hover);
}

.row.active {
  background: var(--bg-selected);
}

.open {
  display: flex;
  flex: 1;
  align-items: center;
  gap: var(--space-2);
  min-width: 0;
  border: 0;
  background: none;
  color: inherit;
  font: inherit;
  text-align: left;
}

.name,
.title {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.name {
  flex: 1;
  min-width: 0;
}

.age {
  flex: none;
  color: var(--text-tertiary);
  font-size: 12px;
  font-variant-numeric: tabular-nums;
}

.left-running {
  flex: none;
  margin-right: 6px;
  color: var(--text-running);
}

/* A session: its agent and name, then the project below the name. The names are
   quiet, so that only the open session stands out. */
.session .open,
.project-row .open {
  display: grid;
  gap: 0;
  padding: 7px var(--inset);
}

.line {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  min-width: 0;
  height: 20px;
}

.state {
  display: flex;
  align-items: center;
}

.title {
  flex: 1;
  min-width: 0;
  color: var(--text-secondary);
  font-size: var(--text-small);
  transition: color var(--duration-fast) var(--ease-out);
}

.session.active .title {
  color: var(--text-primary);
}

.day {
  padding: var(--space-3) var(--inset) var(--space-1);
  color: var(--text-tertiary);
  font-size: 12px;
}

/* What the agent does now. */
.live {
  color: var(--text-secondary);
}

/* Under the name, not under the logo. */
.second {
  height: 16px;
  padding-left: calc(14px + var(--space-2));
  color: var(--text-tertiary);
  font-size: 12px;
}

/* What was said, with the words of the search. */
.said {
  height: 18px;
  color: var(--text-secondary);
}

.found {
  border-radius: 3px;
  background: var(--bg-match);
  color: var(--text-primary);
}

.branch-mark {
  flex: none;
  margin-right: calc(-1 * var(--space-1));
}

.project-name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  transition: color var(--duration-fast) var(--ease-out);
}

button .project-name[title]:hover {
  color: var(--text-primary);
}

.logo {
  flex: none;
  opacity: 0.8;
}

.session.active .logo {
  opacity: 1;
}

/* Renaming keeps the row as it is. Only the title becomes editable. */
.rename {
  height: 20px;
  font-size: var(--text-small);
  caret-color: var(--accent-text);
}

.rename::selection {
  background: color-mix(in srgb, var(--accent) 35%, transparent);
  color: var(--text-primary);
}

.unseen {
  width: 6px;
  height: 6px;
  margin-right: 6px;
  border-radius: 50%;
  background: var(--text-success);
}

.unseen.failed {
  background: var(--text-danger);
}

.more {
  gap: var(--space-2);
  width: 100%;
  height: 32px;
  padding: 0 var(--inset);
  border: 0;
  background: none;
  color: var(--text-tertiary);
  font-size: var(--text-small);
}

.more:hover {
  color: var(--text-primary);
}

/* The chevron that folds the subagents of a session away. */
.fold {
  display: inline-flex;
  flex: none;
  align-items: center;
  justify-content: center;
  width: 16px;
  height: 16px;
  margin-left: auto;
  color: var(--text-tertiary);
}

.fold:hover {
  color: var(--text-primary);
}

/* A subagent: one slim line under its session. */
.subagent {
  width: 100%;
  height: 26px;
  gap: var(--space-2);
  padding: 0 var(--inset) 0 var(--indent);
  border: 0;
  background: none;
  color: var(--text-tertiary);
  font: inherit;
  font-size: 12px;
  text-align: left;
}

.subagent:hover,
.subagent.active {
  color: var(--text-primary);
}

.failed {
  flex: none;
  color: color-mix(in srgb, var(--text-danger) 60%, var(--text-tertiary));
}

/* The tree. Each subagent hangs from the line of its session with a rounded
   corner. The line goes on below the corner of every branch but the last.
   The color is solid, so that it stays the same where the pieces overlap. */
.subagents {
  --line: color-mix(in srgb, var(--text-tertiary) 50%, var(--bg-root));
  --corner: 8px;
  --trunk: calc(var(--inset) + 7px);
  --elbow: 13px;
  --lead: var(--space-1);
  --indent: calc(var(--trunk) + var(--corner) + var(--space-2));
}

.branch {
  position: relative;
  min-width: 0;
}

.branch::before,
.branch:not(:last-child)::after {
  position: absolute;
  left: var(--trunk);
  pointer-events: none;
  content: "";
}

.branch::before {
  top: 0;
  width: var(--corner);
  height: var(--elbow);
  border-bottom: 1px solid var(--line);
  border-left: 1px solid var(--line);
  border-bottom-left-radius: 6px;
}

.branch:first-child::before {
  top: calc(-1 * var(--lead));
  height: calc(var(--elbow) + var(--lead));
}

.branch:not(:last-child)::after {
  top: calc(var(--elbow) - 6px);
  bottom: 0;
  border-left: 1px solid var(--line);
}

/* States */

.waiting {
  color: var(--text-warning);
  font-size: 12px;
}

.working {
  font-size: 12px;
}

/* The buttons take the place of the age, and the name gets shorter for them. */
.actions {
  --control-size: 24px;
  --hit-target: 24px;

  position: absolute;
  top: 5px;
  right: 6px;
  display: flex;
  opacity: 0;
  pointer-events: none;
}

.session:is(:hover, :focus-within) .actions,
.project-row:is(:hover, :focus-within) .actions,
.branch:is(:hover, :focus-within) .actions {
  opacity: 1;
  pointer-events: auto;
}

.branch .actions {
  top: 1px;
}

.branch:is(:hover, :focus-within) .subagent {
  padding-right: 32px;
}

.session:is(:hover, :focus-within) .first,
.project-row:is(:hover, :focus-within) .first {
  padding-right: 46px;
}

.session:is(:hover, :focus-within) .state {
  display: none;
}

.empty {
  display: grid;
  justify-items: start;
  gap: var(--space-3);
  padding: var(--space-2);
  color: var(--text-secondary);
  font-size: var(--text-small);
  line-height: 1.5;
}

/* A clone that runs or just ended, above the sessions. */
.clones {
  display: grid;
  gap: 2px;
  margin: 0;
  padding: 0;
  list-style: none;
}

.clone-row {
  position: relative;
  display: flex;
  align-items: center;
  min-width: 0;
  border-radius: var(--radius-medium);
  color: var(--text-secondary);
}

.clone-row:hover {
  background: var(--bg-hover);
}

.clone-open {
  display: grid;
  flex: 1;
  gap: 0;
  min-width: 0;
  padding: 7px var(--inset);
  border: 0;
  background: none;
  color: inherit;
  font: inherit;
  text-align: left;
}

.clone-line {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  min-width: 0;
  height: 20px;
}

.clone-name {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  color: var(--text-primary);
  font-size: var(--text-small);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.clone-state {
  height: 16px;
  padding-left: calc(14px + var(--space-2));
  overflow: hidden;
  color: var(--text-tertiary);
  font-size: 12px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.clone-actions {
  --control-size: 24px;
  --hit-target: 24px;

  display: flex;
  flex: none;
  align-items: center;
  padding-right: 6px;
}

.clone-action {
  padding: 0 var(--space-1);
  border: 0;
  border-radius: var(--radius-small);
  background: none;
  color: var(--text-secondary);
  font: inherit;
  font-size: 12px;
  transition: color var(--duration-fast) var(--ease-out);
}

.clone-action:hover {
  color: var(--text-primary);
}

.clone-failed {
  flex: none;
  color: var(--text-danger);
}

.clone-done {
  flex: none;
  color: var(--text-success);
}

.clone-cancelled {
  flex: none;
  color: var(--text-tertiary);
}

.clone-bar {
  position: absolute;
  right: var(--inset);
  bottom: 2px;
  left: var(--inset);
  height: 2px;
  overflow: hidden;
  border-radius: 1px;
  background: var(--bg-hover);
  pointer-events: none;
}

.clone-fill {
  display: block;
  height: 100%;
  border-radius: 1px;
  background: var(--accent);
  transition: width var(--duration-standard) var(--ease-out);
}

.clone-fill.unknown {
  width: 30%;
  animation: clone-slide 1.2s var(--ease-out) infinite;
}

.clone-fill.stalled {
  background: var(--text-warning);
}

@keyframes clone-slide {
  from {
    transform: translateX(-110%);
  }
  to {
    transform: translateX(340%);
  }
}

.empty p,
.note {
  margin: 0;
}

.note {
  padding: var(--space-1) var(--space-2);
  color: var(--text-secondary);
  font-size: var(--text-small);
}

.problem {
  color: var(--text-danger);
  overflow-wrap: anywhere;
}
</style>
