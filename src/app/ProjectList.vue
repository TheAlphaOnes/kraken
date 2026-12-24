<script setup lang="ts">
import { storeToRefs } from "pinia";
import { computed, nextTick, onScopeDispose, shallowReactive, shallowRef, useTemplateRef, watch } from "vue";
import { Archive, ArchiveBox, ChatPlus, ChevronDown, ChevronRight, FolderAdd, FolderOpen, Magnifier, MinusCircle, MoreH, Pen, Trash2 } from "reicon-vue";
import { shortAge } from "../lib/age";
import AgentLogo from "../features/chat/AgentLogo.vue";
import { useAgentsStore } from "../features/chat/agents/agents-store";
import { useChatsStore, type Chat } from "../features/chat/chats-store";
import { useSidebarStore } from "./sidebar-store";
import type { Subagent } from "../features/chat/conversation";
import { projectApi, type ProjectInfo } from "../features/project/api";
import { baseName, useProjectStore } from "../features/project/project-store";
import { useTerminalsStore } from "../features/terminal/terminals-store";
import Button from "../ui/Button.vue";
import ConfirmDialog from "../ui/ConfirmDialog.vue";
import ContextMenu, { type MenuItem } from "../ui/ContextMenu.vue";
import IconButton from "../ui/IconButton.vue";

/** The user wants to see a chat, or the project that is now open. */
const emit = defineEmits<{ chat: []; project: [] }>();

const STATUS: Record<Subagent["status"], string> = {
  running: "Working",
  done: "Done",
  failed: "Failed",
};

/** Older sessions are behind a button. */
const FEW = 8;

const store = useProjectStore();
const { projects, openPath, isReady, error } = storeToRefs(store);
const chats = useChatsStore();
const sidebar = useSidebarStore();
const terminals = useTerminalsStore();
const agents = useAgentsStore();

/** Ages are shown in minutes, so this is often enough. */
const now = shallowRef(Date.now());
const clock = window.setInterval(() => (now.value = Date.now()), 30_000);
onScopeDispose(() => window.clearInterval(clock));

/** Two letters, such as "KC" for "kraken-code", so projects tell apart at a glance. */
function initialsOf(name: string): string {
  const words = name.split(/[\s._-]+/).filter(Boolean);
  const letters = words.length > 1 ? words[0][0] + words[1][0] : name.slice(0, 2);
  return letters.toUpperCase();
}

/** The same name always gets the same color. */
function hueOf(name: string): number {
  return [...name].reduce((hash, letter) => (hash * 31 + letter.charCodeAt(0)) % 360, 7);
}

/** The model of a chat, or its agent before one was chosen. */
function setupOf(chat: Chat): string {
  return chat.setup.model?.name ?? agents.agentOf(chat.setup).name;
}

const root = useTemplateRef<HTMLElement>("root");
const query = shallowRef("");
const showingAll = shallowRef(false);
const menu = shallowRef<{
  x: number;
  y: number;
  label: string;
  groups: MenuItem[][];
} | null>(null);
const renaming = shallowRef<{ id: string; title: string } | null>(null);
const removing = shallowRef<{ type: "project"; project: ProjectInfo } | { type: "chat"; chat: Chat } | null>(null);

// Every session of every project is in the list, so read them all.
watch(
  [projects, isReady],
  () => {
    for (const { path, isMissing } of projects.value) {
      if (!isMissing) void chats.load(path);
    }
  },
  { immediate: true },
);

const available = computed(
  () => new Set(projects.value.filter(({ isMissing }) => !isMissing).map(({ path }) => path)),
);

const allSessions = computed(() => chats.allChats().filter((chat) => available.value.has(chat.project)));

/** A project whose sessions fill the list, like a folder that opens in place. */
const projectFilter = shallowRef<string | null>(null);

function projectName(path: string): string {
  return projects.value.find(({ path: known }) => known === path)?.name ?? baseName(path);
}

/** The sessions that were put away, kept out of the main list. */
const archived = computed(() => chats.archivedChats().filter((chat) => available.value.has(chat.project)));

/** The subagents of a session are folded away until the session is tapped. */
const expanded = shallowReactive(new Set<string>());

function toggleSubagents(chat: Chat): void {
  if (expanded.has(chat.id)) expanded.delete(chat.id);
  else expanded.add(chat.id);
}

const sessions = computed(() => {
  const scoped = projectFilter.value
    ? allSessions.value.filter((chat) => chat.project === projectFilter.value)
    : allSessions.value;
  const wanted = query.value.trim().toLowerCase();
  if (!wanted) return scoped;
  return scoped.filter((chat) => {
    const project = projects.value.find(({ path }) => path === chat.project)?.name ?? baseName(chat.project);
    return chat.title.toLowerCase().includes(wanted) || project.toLowerCase().includes(wanted);
  });
});

const rows = computed(() => {
  if (sidebar.showArchived) return archivedRows.value;
  const shown = query.value.trim() || showingAll.value ? sessions.value : sessions.value.slice(0, FEW);
  return shown.flatMap((chat) => {
    const project = projects.value.find(({ path }) => path === chat.project);
    return project ? [{ chat, project }] : [];
  });
});

const hiddenCount = computed(() => {
  if (query.value.trim() || showingAll.value) return 0;
  return Math.max(0, sessions.value.length - FEW);
});

const archivedRows = computed(() =>
  archived.value.flatMap((chat) => {
    const project = projects.value.find(({ path }) => path === chat.project);
    return project ? [{ chat, project }] : [];
  }),
);

const showsSearch = computed(
  () => projects.value.length > 1 || allSessions.value.length > 1 || query.value,
);

/** Opens a folder and shows the project that is now open. */
async function chooseProject() {
  await store.choose();
  if (openPath.value) emit("project");
}

async function openChat({ id, project }: Chat) {
  await store.open(project);
  if (openPath.value !== project) return;
  chats.open(id);
  emit("chat");
}

async function showSubagent(chat: Chat, id: string) {
  await openChat(chat);
  if (chats.active?.id === chat.id) chats.showSubagent(chat, id);
}

async function createChat(path: string) {
  await store.open(path);
  if (openPath.value !== path) return;
  chats.create(path);
  emit("chat");
}

/** A new chat in the open project, or the first one there is. */
async function newChat() {
  const current = projects.value.find(({ path }) => path === openPath.value);
  const path = current && !current.isMissing ? current.path : projects.value.find(({ isMissing }) => !isMissing)?.path;
  if (path) {
    await createChat(path);
    return;
  }
  await chooseProject();
  if (openPath.value) {
    chats.create(openPath.value);
    emit("chat");
  }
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

async function confirmRemoval() {
  const target = removing.value;
  removing.value = null;
  if (target?.type === "chat") chats.remove(target.chat.id);
  if (target?.type !== "project") return;
  const { path } = target.project;
  await Promise.all([chats.closeAll(path), terminals.closeAll(path)]);
  await store.remove(path);
}

function openMenu(event: MouseEvent, label: string, groups: MenuItem[][]) {
  menu.value = { x: event.clientX, y: event.clientY, label, groups };
}

const reveal = (path: string) =>
  projectApi.reveal(path).catch((reason) => {
    error.value = String(reason);
  });

function projectMenu(event: MouseEvent, project: ProjectInfo) {
  const { path, isMissing } = project;
  const remove = {
    label: "Remove from the list",
    icon: MinusCircle,
    isDanger: true,
    run: () => (removing.value = { type: "project", project }),
  };
  const use = [
    { label: "New chat", icon: ChatPlus, run: () => void createChat(path) },
    { label: "Show in Finder", icon: FolderOpen, run: () => void reveal(path) },
  ];
  openMenu(event, `Actions for ${project.name}`, isMissing ? [[remove]] : [use, [remove]]);
}

function chatMenu(event: MouseEvent, chat: Chat) {
  const archive = chat.isArchived
    ? { label: "Unarchive", icon: ArchiveBox, run: () => void chats.setArchived(chat.id, false) }
    : { label: "Archive", icon: Archive, run: () => void chats.setArchived(chat.id, true) };
  openMenu(event, `Actions for ${chat.title}`, [
    [{ label: "Rename", icon: Pen, run: () => void startRename(chat) }],
    [archive],
    [{ label: "Delete", icon: Trash2, isDanger: true, run: () => (removing.value = { type: "chat", chat }) }],
  ]);
}
</script>

<template>
  <section ref="root" class="projects" aria-label="Sessions">
    <header class="header">
      <h2 class="heading">
        {{ sidebar.showArchived ? "Archived" : projectFilter ? projectName(projectFilter) : "Sessions" }}
      </h2>
      <span class="header-actions">
        <button v-if="projectFilter" type="button" class="clear-filter" @click="projectFilter = null">
          All sessions
        </button>
        <IconButton small :icon="ChatPlus" label="New chat" @click="newChat" />
        <IconButton small :icon="FolderAdd" label="Open a folder" @click="chooseProject" />
      </span>
    </header>

    <label v-if="showsSearch" class="search">
      <Magnifier :size="14" aria-hidden="true" />
      <input
        v-model="query"
        class="field"
        type="text"
        placeholder="Search"
        aria-label="Search sessions and projects"
        autocomplete="off"
        spellcheck="false"
        @keydown.esc="query = ''"
      />
    </label>

    <p v-if="error ?? chats.error" class="note problem" role="alert">
      {{ error ?? chats.error }}
    </p>

    <div v-if="isReady && projects.length === 0" class="empty">
      <p>A project is a folder. Its chats, drawings and terminals stay with it.</p>
      <Button @click="chooseProject">Open a folder</Button>
    </div>
    <div v-else-if="isReady && allSessions.length === 0 && !query" class="empty">
      <p>No sessions yet.</p>
      <Button @click="newChat">New chat</Button>
    </div>
    <p v-else-if="sessions.length === 0 && query" class="note">Nothing matches your search.</p>

    <ul class="list">
      <li v-for="{ chat, project } in rows" :key="chat.id" class="session-item">
        <div
          class="row session"
          :class="{ active: chat.project === openPath && chat.id === chats.active?.id && !chats.shownSubagent }"
          @contextmenu.prevent="chatMenu($event, chat)"
        >
          <div v-if="renaming?.id === chat.id" class="open editing">
            <span class="project-tag">
              <span class="badge small" :style="{ '--hue': hueOf(project.name) }" aria-hidden="true">
                {{ initialsOf(project.name) }}
              </span>
              <span class="project-name">{{ project.name }}</span>
            </span>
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
            <span class="detail">
              <AgentLogo class="logo" :agent="chat.setup.agent" :size="12" />
              <span class="name">{{ setupOf(chat) }}</span>
            </span>
          </div>
          <template v-else>
            <button
              type="button"
              class="open"
              :title="chat.title"
              :aria-current="chat.id === chats.active?.id ? 'true' : undefined"
              @click="openChat(chat); toggleSubagents(chat)"
              @dblclick="startRename(chat)"
            >
              <span
                class="project-tag"
                :title="`Show only ${project.name}`"
                @click.stop="projectFilter = chat.project"
                @contextmenu.prevent.stop="projectMenu($event, project)"
                @dblclick.stop
              >
                <span class="badge small" :style="{ '--hue': hueOf(project.name) }" aria-hidden="true">
                  {{ initialsOf(project.name) }}
                </span>
                <span class="project-name">{{ project.name }}</span>
              </span>
              <span class="title">{{ chat.title }}</span>
              <span class="detail">
                <AgentLogo class="logo" :agent="chat.setup.agent" :size="12" />
                <span class="name">{{ setupOf(chat) }}</span>
                <span v-if="chats.isWaiting(chat)" class="waiting">Needs you</span>
                <span v-else-if="chat.isWorking" class="working" data-progress role="img" aria-label="Working" />
                <span v-else class="age">{{ shortAge(chat.updatedAt, now) }}</span>
                <span
                  v-if="chats.subagentsOf(chat).length > 0"
                  class="fold"
                  aria-hidden="true"
                >
                  <ChevronDown v-if="expanded.has(chat.id)" :size="12" />
                  <ChevronRight v-else :size="12" />
                </span>
              </span>
            </button>
            <span class="actions">
              <IconButton
                small
                :icon="MoreH"
                :label="`Actions for ${chat.title}`"
                @click="chatMenu($event, chat)"
              />
            </span>
          </template>
        </div>
        <ul
          v-if="expanded.has(chat.id) && chats.subagentsOf(chat).length > 0"
          class="subagents"
          :aria-label="`Subagents of ${chat.title}`"
        >
          <li v-for="subagent in chats.subagentsOf(chat)" :key="subagent.id" class="branch">
            <button
              type="button"
              class="row subagent"
              :class="{ active: chat.id === chats.active?.id && subagent.id === chats.shownSubagent }"
              :title="subagent.task"
              @click="showSubagent(chat, subagent.id)"
            >
              <AgentLogo class="logo" :agent="chat.setup.agent" :size="12" />
              <span class="name">{{ subagent.task }}</span>
              <span
                v-if="subagent.status !== 'done'"
                class="status"
                :class="subagent.status"
                role="img"
                :aria-label="STATUS[subagent.status]"
              />
            </button>
          </li>
        </ul>
      </li>
      <li v-if="hiddenCount > 0" class="more-item">
        <button type="button" class="row more" @click="showingAll = true">
          Show {{ hiddenCount }} older session{{ hiddenCount === 1 ? "" : "s" }}
        </button>
      </li>
    </ul>

    <ContextMenu v-if="menu" v-bind="menu" @close="menu = null" />
    <ConfirmDialog
      v-if="removing"
      :title="
        removing.type === 'chat'
          ? `Delete “${removing.chat.title}”?`
          : `Remove “${removing.project.name}” from the list?`
      "
      :confirm-label="removing.type === 'chat' ? 'Delete chat' : 'Remove project'"
      @confirm="confirmRemoval"
      @cancel="removing = null"
    >
      <template v-if="removing.type === 'chat'">Its file goes to the Trash.</template>
      <template v-else>
        The folder stays as it is. Its terminals close and its agents stop. The chats and drawings are there again when
        you open the folder again.
      </template>
    </ConfirmDialog>
  </section>
</template>

<style scoped>
.projects {
  /* Buttons the size of a row, which is the smallest they can be hit at. */
  --control-size: 28px;
  --hit-target: 28px;
  --badge-size: 18px;
  --inset: 10px;

  display: flex;
  flex-direction: column;
  gap: var(--space-1);
  padding: var(--space-2);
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
  align-items: center;
  gap: 2px;
}

.heading {
  margin: 0;
  color: var(--text-tertiary);
  font-size: 12px;
  font-weight: 500;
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
  gap: var(--space-2);
}

.session-item {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: var(--space-1);
  min-width: 0;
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

/* A session: project, title, then who answers and when. */
.session .open {
  display: grid;
  gap: 4px;
  padding: 8px var(--inset);
}

.title {
  color: var(--text-primary);
  font-size: 14px;
  font-weight: 500;
  line-height: 20px;
}

.detail {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
  color: var(--text-tertiary);
  font-size: 12px;
  line-height: 16px;
}

.project-tag {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  min-width: 0;
  margin: -2px -4px;
  padding: 2px 4px;
  border-radius: var(--radius-small);
  color: var(--text-secondary);
  font-size: 11px;
  font-weight: 500;
  line-height: 16px;
  cursor: pointer;
  transition:
    background-color var(--duration-fast) var(--ease-out),
    color var(--duration-fast) var(--ease-out);
}

.project-tag:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.project-tag:active {
  background: var(--bg-selected);
}

.project-name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.badge {
  display: grid;
  flex: none;
  place-items: center;
  width: var(--badge-size);
  height: var(--badge-size);
  border-radius: 4px;
  background: hsl(var(--hue) 50% 45% / 0.25);
  color: hsl(var(--hue) 75% 75%);
  font-size: 9px;
  font-weight: 800;
  letter-spacing: 0.02em;
}

.badge.small {
  width: 16px;
  height: 16px;
  border-radius: 3px;
  font-size: 8px;
}

.logo {
  flex: none;
}

/* Renaming keeps the row as it is. Only the title becomes editable. */
.editing {
  background: var(--bg-selected);
  border-radius: var(--radius-medium);
}

.rename {
  height: 20px;
  font-size: 14px;
  line-height: 20px;
  caret-color: var(--accent);
}

.rename::selection {
  background: color-mix(in srgb, var(--accent) 35%, transparent);
  color: var(--text-primary);
}

.more {
  height: 28px;
  padding-left: var(--inset);
  color: var(--text-tertiary);
  font-size: var(--text-small);
}

.more:hover {
  color: var(--text-primary);
}

.clear-filter {
  height: 22px;
  padding: 0 var(--space-2);
  border: 0;
  border-radius: var(--radius-small);
  background: var(--bg-hover);
  color: var(--text-secondary);
  font: inherit;
  font-size: 11px;
}

.clear-filter:hover {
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

.status {
  flex: none;
  width: 6px;
  height: 6px;
  border-radius: 50%;
}

.status.running {
  background: var(--text-running);
}

.status.failed {
  background: var(--text-danger);
}

/* The tree. Each subagent hangs from the line of its session with a rounded
   corner. The line goes on below the corner of every branch but the last.
   The pieces never overlap, because the lines are see-through. */
.subagents {
  --line: var(--border-default);
  --corner: 8px;
  --trunk: calc(var(--inset) + 6px);
  --elbow: 13px;
  --lead: 6px;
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
  flex: none;
  color: var(--accent);
  font-weight: 500;
}

.working {
  flex: none;
  width: 6px;
  height: 6px;
  margin-right: 2px;
  border-radius: 50%;
  background: var(--text-running);
}

@media (prefers-reduced-motion: no-preference) {
  .working {
    animation: breathe 1.6s ease-in-out infinite alternate;
  }
}

@keyframes breathe {
  to {
    opacity: 0.35;
  }
}

/* Takes no room until it is needed, so names can use the full width. */
.actions {
  position: absolute;
  inset-block: 0;
  right: 6px;
  display: flex;
  align-items: center;
  gap: 2px;
  opacity: 0;
  pointer-events: none;
}

.row:hover .actions,
.row:focus-within .actions {
  opacity: 1;
  pointer-events: auto;
}

.session:hover .age,
.session:hover .waiting,
.session:hover .working,
.session:hover .fold,
.session:focus-within .age,
.session:focus-within .waiting,
.session:focus-within .working,
.session:focus-within .fold {
  visibility: hidden;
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
