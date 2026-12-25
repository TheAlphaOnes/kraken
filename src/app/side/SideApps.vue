<script setup lang="ts">
import { storeToRefs } from "pinia";
import { computed, defineAsyncComponent, nextTick, onBeforeUnmount, shallowRef, useTemplateRef, watch } from "vue";
import ChangedFiles from "../../features/changes/ChangedFiles.vue";
import { useChangesStore } from "../../features/changes/changes-store";
import BrowserPreview from "../../features/chat/BrowserPreview.vue";
import { useChatsStore } from "../../features/chat/chats-store";
import type { UserMessage } from "../../features/chat/conversation";
import { useDrawingsStore } from "../../features/diagrams/drawings-store";
import { isDirty, useOpenFilesStore } from "../../features/editor/open-files-store";
import type { Match } from "../../features/project/api";
import FileTree from "../../features/project/FileTree.vue";
import ProjectSearch from "../../features/project/ProjectSearch.vue";
import { baseName, useProjectStore } from "../../features/project/project-store";
import { titleOf as terminalTitle, useTerminalsStore } from "../../features/terminal/terminals-store";
import { titleOf as pageTitle, useWebStore } from "../../features/web/web-store";
import { GLIDE } from "../../ui/motion";
import { commentsAsContent } from "../chat-context";
import type { ViewId } from "../views";
import SideHeader from "./SideHeader.vue";
import SidePager from "./SidePager.vue";
import { SIDE_APPS, type SideAppId } from "./side-apps";
import { useSideAppsStore } from "./side-apps-store";

/** The apps of the right sidebar. Each has a list, and shows one thing of it when the center does not. */
const { isOpen } = defineProps<{ isOpen: boolean }>();
type Place = Pick<Match, "line" | "column" | "length">;
const emit = defineEmits<{
  file: [path: string, place?: Place];
  view: [view: ViewId];
  message: [content: UserMessage["content"]];
  chat: [];
  search: [];
}>();

const Scratchpad = defineAsyncComponent(() => import("../../features/scratchpad/Scratchpad.vue"));
const EditorView = defineAsyncComponent(() => import("../../features/editor/EditorView.vue"));
const ChangesView = defineAsyncComponent(() => import("../../features/changes/ChangesView.vue"));
const TerminalSessions = defineAsyncComponent(() => import("../../features/terminal/TerminalSessions.vue"));
const TerminalView = defineAsyncComponent(() => import("../../features/terminal/TerminalView.vue"));
const WebPages = defineAsyncComponent(() => import("../../features/web/WebPages.vue"));
const WebView = defineAsyncComponent(() => import("../../features/web/WebView.vue"));
const DrawingSessions = defineAsyncComponent(() => import("../../features/diagrams/DrawingSessions.vue"));
const DiagramView = defineAsyncComponent(() => import("../../features/diagrams/DiagramView.vue"));
const ChatSubagents = defineAsyncComponent(() => import("../../features/chat/ChatSubagents.vue"));
const ProjectItems = defineAsyncComponent(() => import("../../features/github/ProjectItems.vue"));

const side = useSideAppsStore();
const { app, area, isMoving, settled, isShown } = storeToRefs(side);
watch(
  () => isOpen,
  (isOpen) => (isShown.value = isOpen),
  { immediate: true, flush: "sync" },
);

const { openPath, folder } = storeToRefs(useProjectStore());
const chats = useChatsStore();
const { active: chat } = storeToRefs(chats);
const openFiles = useOpenFilesStore();
const { active: file, activePath } = storeToRefs(openFiles);
const { active: change } = storeToRefs(useChangesStore());
const { active: page } = storeToRefs(useWebStore());
const { active: drawing } = storeToRefs(useDrawingsStore());
const { tabs, activeId } = storeToRefs(useTerminalsStore());
const terminal = computed(() => tabs.value.find(({ id }) => id === activeId.value));

/** Opens one thing here. The center has it already when it shows the same view. */
function openOne(id: SideAppId) {
  if (!side.isInCenter(id)) side.opened.add(id);
}

function openFile(path: string, place?: Place) {
  if (side.isInCenter("files")) return emit("file", path, place);
  openOne("files");
  void openFiles.open(path, place && { line: place.line, column: place.column, length: place.length });
}

function enlarge(id: SideAppId) {
  const view = SIDE_APPS.find((app) => app.id === id)?.view;
  if (view) emit("view", view);
}

/**
 * The view that leaves the center can still have the terminal or the page that comes here, so it goes first.
 * What opens again here also must not take the focus from the center.
 */
const isCalm = shallowRef(true);
let timer: number | undefined;
watch(
  area,
  () => {
    window.clearTimeout(timer);
    settled.value = null;
    isCalm.value = false;
    timer = window.setTimeout(() => {
      isCalm.value = true;
      if (!isMoving.value) settled.value = app.value;
    }, GLIDE.slow * 1000);
  },
  { flush: "sync" },
);
onBeforeUnmount(() => window.clearTimeout(timer));

function settle(id: SideAppId) {
  isMoving.value = false;
  if (isCalm.value) settled.value = id;
}

const tree = useTemplateRef("tree");
const search = useTemplateRef("search");
/** The search takes the place of the file tree. */
const isSearching = shallowRef(false);

async function showFiles(searches: boolean) {
  app.value = "files";
  isSearching.value = searches;
  await nextTick(); // What is hidden cannot take the focus.
}

defineExpose({
  findFile: async () => {
    await showFiles(false);
    tree.value?.focusSearch();
  },
  searchProject: async (text?: string) => {
    await showFiles(true);
    void search.value?.focus(text);
  },
});
</script>

<template>
  <SidePager v-model="app" :apps="SIDE_APPS" @move="isMoving = true" @settle="settle">
    <template #default="{ id, isVisible }">
      <template v-if="id === 'files'">
        <!-- Stays in place, so that its open folders do too. -->
        <FileTree
          v-show="!isSearching && !(side.showsOne('files') && file)"
          ref="tree"
          :active-path="activePath"
          @search="emit('search')"
          @open="openFile"
          @renamed="openFiles.handleRename"
          @removed="openFiles.handleRemoval"
        />
        <!-- Keeps its results while other apps are open. -->
        <ProjectSearch
          v-if="folder"
          v-show="isSearching && !(side.showsOne('files') && file)"
          ref="search"
          @open="openFile"
          @close="isSearching = false"
        />
        <div v-if="isVisible && side.showsOne('files') && file" class="one code" data-beside :inert="!isCalm">
          <SideHeader
            :title="baseName(file.path)"
            :detail="file.path"
            :note="isDirty(file) ? 'Not saved' : undefined"
            back="All files"
            @back="side.opened.delete('files')"
            @enlarge="enlarge('files')"
          />
          <EditorView class="body" />
        </div>
      </template>

      <template v-else-if="isVisible && openPath">
        <div v-if="id === 'notes'" class="notes">
          <BrowserPreview
            v-if="chat?.browser && !chats.isBrowserShown"
            :port="chat.browser"
            @open="((chats.isBrowserShown = true), emit('chat'))"
            @gone="chat.browser = undefined"
          />
          <Scratchpad :key="openPath" class="body" :project="openPath" />
        </div>

        <template v-else-if="id === 'changes'">
          <div v-if="side.showsOne('changes') && change" class="one" data-beside :inert="!isCalm">
            <SideHeader
              :title="baseName(change.path)"
              :detail="change.path"
              back="All changed files"
              @back="side.opened.delete('changes')"
              @enlarge="enlarge('changes')"
            />
            <ChangesView
              class="body"
              :agent="chat?.setup.agent"
              @open="openFile"
              @send="emit('message', commentsAsContent($event))"
            />
          </div>
          <ChangedFiles
            v-else
            :agent="chat?.setup.agent"
            @open="openOne('changes')"
            @ask="emit('message', [$event])"
          />
        </template>

        <template v-else-if="id === 'terminal'">
          <div v-if="side.showsOne('terminal')" class="one" data-beside>
            <SideHeader
              :title="terminal ? terminalTitle(terminal) : 'Terminal'"
              back="All terminals"
              @back="side.opened.delete('terminal')"
              @enlarge="enlarge('terminal')"
            />
            <TerminalView v-if="settled === 'terminal'" :key="folder ?? ''" class="body" />
          </div>
          <TerminalSessions v-else @open="openOne('terminal')" />
        </template>

        <template v-else-if="id === 'web'">
          <div v-if="side.showsOne('web')" class="one" data-beside>
            <SideHeader
              :title="page ? pageTitle(page) : 'Browser'"
              back="All pages"
              @back="side.opened.delete('web')"
              @enlarge="enlarge('web')"
            />
            <WebView v-if="settled === 'web'" class="body" @manage="emit('view', 'settings')" />
          </div>
          <WebPages v-else @open="openOne('web')" />
        </template>

        <template v-else-if="id === 'draw'">
          <div v-if="side.showsOne('draw')" class="one" data-beside :inert="!isCalm">
            <SideHeader
              :title="drawing?.name ?? 'Draw'"
              back="All drawings"
              @back="side.opened.delete('draw')"
              @enlarge="enlarge('draw')"
            />
            <DiagramView v-if="settled === 'draw'" class="body" />
          </div>
          <DrawingSessions v-else @open="openOne('draw')" />
        </template>

        <ChatSubagents v-else-if="id === 'agents'" :chat="chat" />
        <ProjectItems v-else :key="openPath" :project="openPath" @chat="emit('chat')" />
      </template>
    </template>
  </SidePager>
</template>

<style scoped>
/* The views keep room for the bottom bar and the tabs of the center, which are not here. The
   name of the container is theirs too, so that they fit a narrow place in the same way. */
.one {
  --bottom-bar-clearance: var(--space-2);
  --editor-tabs-height: 0px;
}

/* The line numbers have the color of the place behind them. */
.code {
  --bg-panel: var(--bg-root);
}

.one,
.notes {
  display: flex;
  flex-direction: column;
  height: 100%;
}

.body {
  flex: 1;
  height: auto;
  min-height: 0;
}
</style>
