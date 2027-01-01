<script setup lang="ts">
import { storeToRefs } from "pinia";
import { computed, shallowRef, watch } from "vue";
import { Check, ChevronDown, Folder, Layers } from "reicon-vue";
import ChoiceGroup from "../../ui/ChoiceGroup.vue";
import ContextMenu, { type MenuItem } from "../../ui/ContextMenu.vue";
import type { ItemKind } from "../git/github-api";
import { useOpeningStore } from "../git/opening-store";
import { useProjectStore } from "../project/project-store";
import { beginChat, workOf, type Work } from "./begin-chat";
import { useFocusStore } from "./focus-store";
import ItemList from "./ItemList.vue";
import ItemPage from "./ItemPage.vue";
import type { ProjectItem } from "./items-store";
import RunList from "./RunList.vue";
import RunPage from "./RunPage.vue";
import type { ProjectRun } from "./runs-store";

/** The pull requests, the issues and the runs of GitHub Actions, of the open project or of all. Each one can become a chat. */
const emit = defineEmits<{ chat: [] }>();

const TABS = [
  { value: "pullRequest", label: "Pull requests" },
  { value: "issue", label: "Issues" },
  { value: "run", label: "Actions" },
] as const;
const TAB_KEY = "kraken.github-tab";
const kind = shallowRef<ItemKind | "run">(
  TABS.find(({ value }) => value === localStorage.getItem(TAB_KEY))?.value ?? "pullRequest",
);
const shownRun = shallowRef<ProjectRun | null>(null);
const shown = shallowRef<ProjectItem | null>(null);
watch(kind, (kind) => {
  localStorage.setItem(TAB_KEY, kind);
  shown.value = null;
  shownRun.value = null;
  opening.failed = null;
});

/** Goes on when the user leaves this view, and is still here when they come back. */
const opening = useOpeningStore();
const isOpening = ({ project, number }: ProjectItem) =>
  opening.now?.project === project && opening.now.number === number;
const problem = computed(() =>
  opening.failed ? `#${opening.failed.number} did not open. ${opening.failed.reason}` : "",
);
async function begin(item: ProjectItem, work: Work) {
  if (await opening.run(item, () => beginChat(item, work))) emit("chat");
}

const { projects } = storeToRefs(useProjectStore());
const focus = useFocusStore();
const only = computed(() => focus.project?.path);
// What is open can belong to a project that is not listed any more.
watch(only, (path) => {
  if (path && shown.value && shown.value.project !== path) show(null);
  if (path && shownRun.value?.project !== path) shownRun.value = null;
});

const menu = shallowRef<{ x: number; y: number; items: MenuItem[] } | null>(null);
let opener: HTMLElement | null = null;
function chooseProject(event: MouseEvent) {
  opener = event.currentTarget as HTMLElement;
  const { left, bottom } = opener.getBoundingClientRect();
  const item = (label: string, path: string | null, icon: MenuItem["icon"]): MenuItem => ({
    label,
    icon: (only.value ?? null) === path ? Check : icon,
    run: () => {
      show(null);
      shownRun.value = null;
      focus.choose(path);
    },
  });
  const items = projects.value.filter(({ isMissing }) => !isMissing).map(({ name, path }) => item(name, path, Folder));
  menu.value = { x: left, y: bottom, items: [item("All projects", null, Layers), ...items] };
}
function closeMenu(cancelled: boolean) {
  menu.value = null;
  if (cancelled) opener?.focus();
}

function show(item: ProjectItem | null) {
  shown.value = item;
  opening.failed = null;
}
</script>

<template>
  <div class="github">
    <header class="header">
      <h1 class="heading">GitHub</h1>
      <button
        v-if="projects.length > 1"
        type="button"
        class="chooser"
        aria-haspopup="menu"
        :aria-expanded="!!menu"
        title="Choose whose work shows here"
        @click="chooseProject"
      >
        <span class="name">{{ focus.project?.name ?? "All projects" }}</span>
        <ChevronDown :size="12" aria-hidden="true" />
      </button>
      <ChoiceGroup v-model="kind" :options="TABS" label="What to show" />
    </header>
    <ItemPage
      v-if="shown"
      :key="shown.url"
      class="tab one"
      :item="shown"
      :is-opening="isOpening(shown)"
      :problem="problem"
      @close="show(null)"
      @begin="begin(shown, $event)"
    />
    <RunPage
      v-else-if="shownRun"
      :key="shownRun.url"
      class="tab one"
      :run="shownRun"
      @close="shownRun = null"
      @chat="emit('chat')"
    />
    <!-- Kept, so that its search and place are still there after a look at one. -->
    <KeepAlive>
      <ItemList
        v-if="!shown && kind !== 'run'"
        :key="kind"
        class="tab"
        :kind="kind"
        :only="only"
        :is-opening="isOpening"
        :problem="problem"
        @show="show"
        @begin="begin($event, workOf($event))"
        @leave="emit('chat')"
      />
      <RunList
        v-else-if="!shown && !shownRun"
        class="tab"
        :only="only"
        @show="shownRun = $event"
        @leave="emit('chat')"
      />
    </KeepAlive>
    <ContextMenu v-if="menu" v-bind="menu" label="Show the work of" @close="closeMenu" />
  </div>
</template>

<style scoped>
.github {
  display: flex;
  flex-direction: column;
  height: 100%;
}

.header {
  display: flex;
  flex: none;
  align-items: center;
  gap: var(--space-2);
  width: 100%;
  max-width: calc(var(--composer-width) + 2 * var(--space-3));
  margin-inline: auto;
  padding: var(--space-6) var(--space-6) 0;
}

.heading {
  margin: 0;
  font-size: 20px;
  font-weight: 600;
  letter-spacing: -0.02em;
}

.chooser {
  display: flex;
  align-items: center;
  gap: var(--space-1);
  min-width: 0;
  height: 28px;
  margin-right: auto;
  padding: 0 var(--space-2);
  border: 0;
  border-radius: var(--radius-small);
  background: none;
  color: var(--text-secondary);
  font: inherit;
}

.chooser:is(:hover, [aria-expanded="true"]) {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.chooser .name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.header > :last-child {
  flex: none;
  margin-left: auto;
}

.tab {
  flex: 1;
  min-height: 0;
}

/* It lies behind its row, so it comes from the side that the back arrow points away from. */
.one {
  animation: come 220ms var(--ease-out);
}

@keyframes come {
  from {
    opacity: 0;
    transform: translateX(12px);
  }
}
</style>
