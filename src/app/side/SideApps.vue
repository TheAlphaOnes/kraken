<script setup lang="ts">
import { storeToRefs } from "pinia";
import { computed, defineAsyncComponent, nextTick, shallowRef, useTemplateRef, watch } from "vue";
import { Add, ArrowLeft, ArrowRight, FolderOpen, RecordCircle3, SidebarRight, X, type IconComponent } from "reicon-vue";
import CatPerch from "../../features/pet/CatPerch.vue";
import ChangedFiles from "../../features/changes/ChangedFiles.vue";
import { useChatsStore } from "../../features/chat/chats-store";
import type { ChatAction } from "../../features/chat/composer/commands";
import type { UserMessage } from "../../features/chat/conversation";
import type { Match } from "../../features/project/api";
import { useProjectStore } from "../../features/project/project-store";
import AgentPreview from "../../features/web/AgentPreview.vue";
import { agentPageId, useWebStore } from "../../features/web/web-store";
import { isMac, shortcutLabel } from "../../lib/platform";
import ContextMenu, { type MenuItem } from "../../ui/ContextMenu.vue";
import IconButton from "../../ui/IconButton.vue";
import type { ViewId } from "../views";
import SideFiles from "./SideFiles.vue";
import SideList, { type SideEntry } from "./SideList.vue";
import SidePager, { type SidePage } from "./SidePager.vue";
import SideSpace from "./SideSpace.vue";
import { SCRATCHPAD, SIDE_APPS, homeOf, sideApp, type SideAppId } from "./side-apps";
import { HOME, NOTES, useSpacesStore } from "./spaces-store";

/** The right sidebar: what belongs to the view in the center, and beside it the apps that the user opened. */
const { isOpen } = defineProps<{ isOpen: boolean; chatActions: ChatAction[] }>();
const emit = defineEmits<{
  file: [path: string, place?: Pick<Match, "line" | "column" | "length">];
  view: [view: ViewId];
  message: [content: UserMessage["content"]];
  chat: [];
  task: [key: string, chat: string];
  attach: [file: File];
}>();

const Scratchpad = defineAsyncComponent(() => import("../../features/scratchpad/Scratchpad.vue"));
const TerminalSessions = defineAsyncComponent(() => import("../../features/terminal/TerminalSessions.vue"));
const WebPages = defineAsyncComponent(() => import("../../features/web/WebPages.vue"));
const DrawingSessions = defineAsyncComponent(() => import("../../features/diagrams/DrawingSessions.vue"));

const store = useSpacesStore();
const { area, spaces, kept, front, isMoving, isShown, inCenter, problem } = storeToRefs(store);
watch(
  () => isOpen,
  (isOpen) => (isShown.value = isOpen),
  { immediate: true, flush: "sync" },
);

const { openPath, places } = storeToRefs(useProjectStore());
const chats = useChatsStore();
const web = useWebStore();
const { active: chat } = storeToRefs(chats);

const home = computed(() => homeOf(area.value));
const pages = computed<SidePage[]>(() => [
  { id: HOME, label: home.value.label, icon: home.value.icon },
  ...(home.value.id === "notes" ? [] : [{ id: NOTES, label: SCRATCHPAD.label, icon: SCRATCHPAD.icon }]),
  ...spaces.value.map((space) => ({
    id: space.id,
    label: store.titleOf(space),
    detail: (space.app === "files" && space.target) || store.strangerOf(space),
    icon: sideApp(space.app).icon,
    mark: store.markOf(space),
    isLeaving: !kept.value.includes(space),
    canMove: true,
  })),
]);
const byId = computed(() => new Map(spaces.value.map((space) => [space.id, space])));
/** Those that the pager keeps. Their chats stay in memory, the others of the sidebar can give it back. */
const aliveIds = shallowRef<string[]>([]);
watch(
  [aliveIds, byId],
  ([ids, map]) => {
    chats.asideShown = ids.flatMap((id) => {
      const space = map.get(id);
      return space?.app === "chat" && space.target ? [space.target] : [];
    });
  },
  { immediate: true },
);

const menu = shallowRef<{ x: number; y: number; label: string; items: MenuItem[] } | null>(null);
let opener: HTMLElement | null = null;

function closeSpace(id: string) {
  const space = byId.value.get(id);
  if (space) store.close(space);
}

function spaceMenu(id: string, button: HTMLElement) {
  const space = byId.value.get(id);
  if (!space) return;
  const { left, top } = button.getBoundingClientRect();
  opener = button;
  const move = (label: string, icon: IconComponent, by: -1 | 1): MenuItem[] =>
    pager.value?.neighborOf(id, by) ? [{ label, icon, run: () => void pager.value?.moveBy(id, by) }] : [];
  const items: MenuItem[] = [
    ...move("Move left", ArrowLeft, -1),
    ...move("Move right", ArrowRight, 1),
    { label: "Close", icon: X, startsGroup: kept.value.length > 1, run: () => store.close(space) },
  ];
  menu.value = { x: left, y: top - 4, label: store.titleOf(space), items };
}

function closeMenu(isCancelled: boolean) {
  menu.value = null;
  if (isCancelled) opener?.focus();
}

// The list of the apps, open and new.

const isListing = shallowRef(false);
watch(
  () => isOpen,
  (isOpen) => !isOpen && (isListing.value = false),
);
const pager = useTemplateRef("pager");
/** Where the keys were before the list took them. */
let before: HTMLElement | null = null;

function toggleList() {
  if (isListing.value && isOpen) return leaveList(true);
  before = document.activeElement as HTMLElement | null;
  isListing.value = true;
}

/** One that was opened takes the focus by itself. */
function leaveList(isCancelled: boolean) {
  isListing.value = false;
  if (isCancelled) before?.focus();
}

async function goTo(id: string) {
  front.value = id;
  await pager.value?.focusCurrent();
}

const openEntries = computed<SideEntry[]>(() =>
  pages.value
    .filter(({ isLeaving }) => !isLeaving)
    .map(({ id, label, detail, icon, mark }) => ({
      id,
      title: label,
      detail,
      keywords: byId.value.has(id) ? sideApp(byId.value.get(id)!.app).label : label,
      icon,
      mark,
      isCurrent: id === front.value,
      close: byId.value.has(id) ? () => closeSpace(id) : undefined,
      run: () => void goTo(id),
    })),
);

const NEW_LABELS: Partial<Record<SideAppId, string>> = {
  chat: "New agent",
  draw: "Open drawings",
  web: "New browser page",
  terminal: "New terminal",
};

const newEntries = computed<SideEntry[]>(() => {
  if (!openPath.value) return [];
  const taken = inCenter.value;
  const others = places.value.filter(({ path, isMissing }) => path !== openPath.value && !isMissing);
  const elsewhere: SideEntry = {
    id: "elsewhere",
    title: "Agent in another project",
    icon: FolderOpen,
    entries: others.map(({ name, path }) => ({
      id: `in ${path}`,
      title: `New agent in ${name}`,
      icon: RecordCircle3,
      run: () => void store.open("chat", path),
    })),
  };
  // What is there once, and there already, is not offered again.
  const there = new Set([home.value.id, ...kept.value.map(({ app }) => app)]);
  return [
    ...(taken ? [{ id: "move", title: `Move “${taken.title}” here`, icon: SidebarRight, run: taken.move }] : []),
    ...SIDE_APPS.filter((app) => !(app.isSingle && there.has(app.id))).flatMap(({ id, label, icon }) => [
      {
        id: `new ${id}`,
        title: NEW_LABELS[id] ?? `Open ${label.toLowerCase()}`,
        keywords: label,
        icon,
        run: () => void store.open(id),
      },
      ...(id === "chat" && others.length > 0 ? [elsewhere] : []),
    ]),
  ];
});

function closeFront() {
  const space = byId.value.get(front.value);
  if (space) store.close(space);
}

const files = useTemplateRef("files");
async function showFiles() {
  front.value = HOME;
  // What is hidden cannot take the focus, and the pager shows it one tick after the change.
  await nextTick();
  await nextTick();
}

defineExpose({
  toggleList,
  findFile: async () => {
    await showFiles();
    void files.value?.findFile();
  },
  searchProject: async (text?: string) => {
    await showFiles();
    void files.value?.searchProject(text);
  },
});
</script>

<template>
  <div class="apps">
    <SidePager
      ref="pager"
      v-model="front"
      class="pager"
      :pages="pages"
      @move="isMoving = true"
      @settle="store.settle"
      @alive="aliveIds = $event"
      @menu="spaceMenu"
      @close="closeSpace"
      @place="store.place"
    >
      <template #default="{ id, isVisible, isAlive }">
        <template v-if="id === HOME">
          <!-- Stays in place, so that its open folders and results do too. -->
          <div v-show="area === 'editor'" class="home">
            <SideFiles ref="files" @open="(path, place) => emit('file', path, place)" />
          </div>
          <template v-if="openPath">
            <div v-if="home.id === 'notes'" class="home">
              <AgentPreview
                v-if="isVisible && isOpen && area === 'agent' && chat?.browser && !web.aside.has(agentPageId(chat.id))"
                :key="chat.id"
                :chat="chat.id"
                :port="chat.browser"
                @open="store.showAgentBrowser(chat.id)"
                @gone="chats.dropBrowser(chat.id)"
              />
              <Scratchpad :key="openPath" class="notes" :project="openPath" :is-shown="isOpen && front === id" />
            </div>
            <ChangedFiles v-else-if="area === 'changes'" :agent="chat?.setup.agent" @ask="emit('message', [$event])" />
            <TerminalSessions v-else-if="area === 'terminal'" />
            <WebPages v-else-if="area === 'web'" />
            <DrawingSessions v-else-if="area === 'graph'" />
          </template>
        </template>
        <Scratchpad
          v-else-if="id === NOTES && openPath && isAlive"
          :key="openPath"
          :project="openPath"
          :is-shown="isOpen && front === id"
        />
        <SideSpace
          v-else-if="byId.get(id) && isAlive"
          :space="byId.get(id)!"
          :is-visible="isVisible && isOpen"
          :chat-actions="chatActions"
          @file="(path, place) => emit('file', path, place)"
          @view="emit('view', $event)"
          @message="emit('message', $event)"
          @chat="emit('chat')"
          @task="(key, chat) => emit('task', key, chat)"
          @attach="emit('attach', $event)"
        />
      </template>
      <template #start>
        <IconButton v-if="byId.has(front)" small :icon="X" label="Close" @click="closeFront" />
        <CatPerch v-if="isOpen" place="right" />
      </template>
      <template #end="{ hiddenMark }">
        <IconButton
          v-if="openPath"
          small
          class="apps-button"
          data-apps-button
          label="Find or open an app"
          :shortcut="shortcutLabel('J', { shift: !isMac })"
          aria-haspopup="listbox"
          :aria-expanded="isListing"
          @click="toggleList"
        >
          <Add :size="14" aria-hidden="true" />
          <span class="count">{{ openEntries.length }}</span>
          <span v-if="hiddenMark" class="mark" :class="hiddenMark" />
        </IconButton>
      </template>
    </SidePager>
    <p v-if="problem" class="problem" role="alert">{{ problem }}</p>
    <Transition name="menu">
      <SideList v-if="isListing && isOpen" :open="openEntries" :more="newEntries" @leave="leaveList" />
    </Transition>
    <ContextMenu v-if="menu" :key="menu.label" v-bind="menu" is-above @close="closeMenu" />
  </div>
</template>

<style scoped src="./marks.css"></style>
<style scoped>
/* The list lies above the row. */
.apps {
  position: relative;
}

.apps-button.apps-button {
  grid-auto-flow: column;
  gap: 2px;
  width: auto;
  min-width: var(--control-size);
  padding-inline: var(--space-1);
  font-size: 12px;
  font-variant-numeric: tabular-nums;
}

.apps,
.home {
  display: flex;
  flex-direction: column;
  height: 100%;
}

.pager,
.notes {
  flex: 1;
  height: auto;
  min-height: 0;
}

.problem {
  margin: 0;
  padding: var(--space-1) var(--space-4);
  color: var(--text-danger);
  font-size: var(--text-small);
}
</style>
