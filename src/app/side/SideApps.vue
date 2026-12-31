<script setup lang="ts">
import { storeToRefs } from "pinia";
import { computed, defineAsyncComponent, nextTick, shallowRef, useTemplateRef, watch } from "vue";
import { Add, FolderOpen, RecordCircle3, SidebarRight, X } from "reicon-vue";
import CatPerch from "../../features/pet/CatPerch.vue";
import ChangedFiles from "../../features/changes/ChangedFiles.vue";
import { useChatsStore } from "../../features/chat/chats-store";
import type { ChatAction } from "../../features/chat/composer/commands";
import type { UserMessage } from "../../features/chat/conversation";
import type { Match } from "../../features/project/api";
import { useProjectStore } from "../../features/project/project-store";
import AgentPreview from "../../features/web/AgentPreview.vue";
import { agentPageId, useWebStore } from "../../features/web/web-store";
import ContextMenu, { type MenuItem } from "../../ui/ContextMenu.vue";
import IconButton from "../../ui/IconButton.vue";
import type { ViewId } from "../views";
import SideFiles from "./SideFiles.vue";
import SidePager from "./SidePager.vue";
import SideSpace from "./SideSpace.vue";
import { SCRATCHPAD, SIDE_APPS, homeOf, sideApp } from "./side-apps";
import { HOME, NOTES, useSpacesStore } from "./spaces-store";

/** The right sidebar: what belongs to the view in the center, and beside it the apps that the user opened. */
const { isOpen } = defineProps<{ isOpen: boolean; chatActions: ChatAction[] }>();
const emit = defineEmits<{
  file: [path: string, place?: Pick<Match, "line" | "column" | "length">];
  view: [view: ViewId];
  message: [content: UserMessage["content"]];
  chat: [];
  task: [key: string, chat: string];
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
const pages = computed(() => [
  { id: HOME, label: home.value.label, icon: home.value.icon },
  ...(home.value.id === "notes" ? [] : [{ id: NOTES, label: SCRATCHPAD.label, icon: SCRATCHPAD.icon }]),
  ...spaces.value.map((space) => ({
    id: space.id,
    label: store.titleOf(space),
    icon: sideApp(space.app).icon,
    isLeaving: !kept.value.includes(space),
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

function openMenu(button: HTMLElement, label: string, items: MenuItem[]) {
  const { left, top } = button.getBoundingClientRect();
  opener = button;
  menu.value = { x: left, y: top - 4, label, items };
}

function chooseApp(event: MouseEvent) {
  const taken = inCenter.value;
  const button = event.currentTarget as HTMLElement;
  const others = places.value.filter(({ path, isMissing }) => path !== openPath.value && !isMissing);
  const elsewhere: MenuItem = {
    label: "Agent in another project",
    icon: FolderOpen,
    run: () =>
      openMenu(
        button,
        "New chat in another project",
        others.map(({ name, path }) => ({
          label: name,
          icon: RecordCircle3,
          run: () => void store.open("chat", path),
        })),
      ),
  };
  openMenu(button, "Open in the sidebar", [
    ...(taken ? [{ label: `Move “${taken.title}” here`, icon: SidebarRight, run: taken.move }] : []),
    // What the first space shows anyway is not offered again.
    ...SIDE_APPS.filter((app) => !(app.isSingle && app.id === home.value.id)).flatMap(({ id, label, icon }) => [
      { label, icon, run: () => void store.open(id) },
      ...(id === "chat" && others.length > 0 ? [elsewhere] : []),
    ]),
  ]);
}

function spaceMenu(id: string, button: HTMLElement) {
  const space = byId.value.get(id);
  if (space) openMenu(button, store.titleOf(space), [{ label: "Close", icon: X, run: () => store.close(space) }]);
}

function closeMenu(isCancelled: boolean) {
  menu.value = null;
  if (isCancelled) opener?.focus();
}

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
      v-model="front"
      class="pager"
      :pages="pages"
      @move="isMoving = true"
      @settle="store.settle"
      @alive="aliveIds = $event"
      @menu="spaceMenu"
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
              <Scratchpad :key="openPath" class="notes" :project="openPath" />
            </div>
            <ChangedFiles v-else-if="area === 'changes'" :agent="chat?.setup.agent" @ask="emit('message', [$event])" />
            <TerminalSessions v-else-if="area === 'terminal'" />
            <WebPages v-else-if="area === 'web'" />
            <DrawingSessions v-else-if="area === 'graph'" />
          </template>
        </template>
        <Scratchpad v-else-if="id === NOTES && openPath && isAlive" :key="openPath" :project="openPath" />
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
        />
      </template>
      <template #start>
        <IconButton v-if="byId.has(front)" small :icon="X" label="Close" @click="closeFront" />
        <CatPerch v-if="isOpen" place="right" />
      </template>
      <template #end>
        <IconButton
          v-if="openPath"
          small
          :icon="Add"
          label="Open in the sidebar"
          aria-haspopup="menu"
          :aria-expanded="menu !== null"
          @click="chooseApp"
        />
      </template>
    </SidePager>
    <p v-if="problem" class="problem" role="alert">{{ problem }}</p>
    <ContextMenu v-if="menu" :key="menu.label" v-bind="menu" is-above @close="closeMenu" />
  </div>
</template>

<style scoped>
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
