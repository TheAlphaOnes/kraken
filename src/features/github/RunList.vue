<script setup lang="ts">
import { computed, onActivated, onMounted, shallowRef, useId, useTemplateRef, watch } from "vue";
import { CheckCircle, Magnifier } from "reicon-vue";
import { dayGroup, formatDuration, shortAge } from "../../lib/age";
import ChoiceGroup from "../../ui/ChoiceGroup.vue";
import { inGroups } from "../../ui/list-groups";
import RowSkeleton from "../../ui/RowSkeleton.vue";
import { useGithubStore } from "../git/github-store";
import { baseName, useProjectStore } from "../project/project-store";
import RunMark from "./RunMark.vue";
import {
  RUN_STATES,
  WHICH_RUNS,
  isActive,
  isOf,
  noRunsText,
  useRunsStore,
  type ProjectRun,
  type WhichRuns,
} from "./runs-store";
import { useLive } from "./use-live";

/** The last runs of GitHub Actions in one project, or in all. */
const { only } = defineProps<{ only?: string }>();
const emit = defineEmits<{ show: [run: ProjectRun]; leave: [] }>();

const store = useRunsStore();
const projects = useProjectStore();
const github = useGithubStore();
const id = useId();
const field = useTemplateRef<HTMLInputElement>("field");
const list = useTemplateRef<HTMLElement>("list");
const which = shallowRef<WhichRuns>("all");
const query = shallowRef("");

const nameOf = (path: string) => projects.projects.find((project) => project.path === path)?.name ?? baseName(path);
const places = computed(() => (only ? [only] : store.places()));
const all = computed(() => (only ? store.runsOf(only).runs : store.all()));
const isLooking = computed(() => places.value.some((project) => store.runsOf(project).isLooking));
/** One text can be true for several projects, such as a login that is missing. */
const problems = computed(() => new Set(places.value.map((project) => store.runsOf(project).problem).filter(Boolean)));
/** What changes by itself stands first, the rest by day. */
const RUNNING = "Running now";
const tookOf = ({ startedAt, updatedAt }: ProjectRun) =>
  formatDuration(Math.max(0, Math.round((Date.parse(updatedAt) - Date.parse(startedAt)) / 1000)));
const rows = computed(() => {
  const words = query.value.toLowerCase().split(/\s+/).filter(Boolean);
  const matching = all.value.filter((run) => {
    const text = `${run.title} #${run.number} ${run.workflow} ${run.branch} ${nameOf(run.project)}`.toLowerCase();
    return isOf(which.value, run) && words.every((word) => text.includes(word));
  });
  const now = Date.now();
  return matching
    .map((run) => ({
      ...run,
      group: isActive(run) || run.state === "waiting" ? RUNNING : dayGroup(Date.parse(run.startedAt), now),
    }))
    .sort(
      (a, b) =>
        Number(b.group === RUNNING) - Number(a.group === RUNNING) || Date.parse(b.startedAt) - Date.parse(a.startedAt),
    );
});
const groups = computed(() => inGroups(rows.value));

/** An address and not a position, because answers that come later add rows above it. */
const activeUrl = shallowRef("");
const activeIndex = computed(() =>
  Math.max(
    0,
    rows.value.findIndex(({ url }) => url === activeUrl.value),
  ),
);
watch([query, which, () => only], () => (activeUrl.value = ""));
watch(
  activeIndex,
  (index) => {
    // The first one also shows the name of its group.
    if (index === 0) list.value?.scrollTo({ top: 0 });
    else list.value?.querySelector("[aria-selected=true]")?.scrollIntoView({ block: "nearest" });
  },
  { flush: "post" },
);

function handleKey(event: KeyboardEvent) {
  if (event.isComposing) return;
  const { length } = rows.value;
  const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
  const row = rows.value[activeIndex.value];
  if (step !== 0 && length > 0) activeUrl.value = rows.value[(activeIndex.value + step + length) % length].url;
  else if (event.key === "Enter" && row && event.shiftKey) void github.openPage(row.url);
  else if (event.key === "Enter" && row) emit("show", row);
  else if (event.key === "Escape" && query.value) query.value = "";
  else if (event.key === "Escape") emit("leave");
  else return;
  event.preventDefault();
}

const lookAll = () => Promise.all(places.value.map(store.look));
watch(() => places.value.join("\n"), lookAll);
useLive(
  15_000,
  () => all.value.some(isActive),
  () => Promise.all([...new Set(all.value.filter(isActive).map(({ project }) => project))].map(store.look)),
);
const focus = () => field.value?.focus({ preventScroll: true });
onMounted(focus);
// Also when it comes for the first time, and back from the page of one.
onActivated(() => {
  void lookAll();
  focus();
  list.value?.querySelector("[aria-selected=true]")?.scrollIntoView({ block: "nearest" });
});
</script>

<template>
  <section class="page" aria-label="Actions">
    <div class="top">
      <label class="search">
        <Magnifier :size="16" aria-hidden="true" />
        <input
          ref="field"
          v-model="query"
          class="field"
          type="text"
          role="combobox"
          placeholder="Search runs"
          aria-label="Search runs"
          aria-expanded="true"
          :aria-controls="id"
          :aria-activedescendant="rows.length > 0 ? `${id}-${activeIndex}` : undefined"
          autocomplete="off"
          spellcheck="false"
          @keydown="handleKey"
        />
      </label>
      <ChoiceGroup v-model="which" :options="WHICH_RUNS" label="Which ones" />
    </div>

    <!-- Pressing the mouse here must not take the focus out of the search. -->
    <div :id="id" ref="list" class="list" role="listbox" aria-label="Runs" @mousedown.prevent>
      <div v-for="group in groups" :key="group.title" role="group" :aria-label="group.title">
        <p class="group-name" role="presentation">
          {{ group.title }} <span class="count">{{ group.rows.length }}</span>
        </p>
        <div
          v-for="{ row, index } in group.rows"
          :id="`${id}-${index}`"
          :key="row.url"
          class="entry rich"
          :class="{ active: index === activeIndex }"
          role="option"
          :aria-selected="index === activeIndex"
          :title="row.title"
          @mousemove="activeUrl = row.url"
          @click="emit('show', row)"
        >
          <RunMark :state="row.state" />
          <span class="lines">
            <span class="title">{{ row.title }}</span>
            <span class="second">
              <span v-if="row.state === 'failed'" class="bad">Failed</span>
              <span v-else-if="row.state === 'waiting'" class="warn">{{ RUN_STATES.waiting }}</span>
              <span v-if="!only" class="long">{{ nameOf(row.project) }}</span>
              <span class="long">{{ row.workflow }} #{{ row.number }}</span>
              <span class="tag long">{{ row.branch }}</span>
            </span>
          </span>
          <span v-if="!isActive(row) && row.state !== 'waiting'" class="took">{{ tookOf(row) }}</span>
          <span class="age">{{ shortAge(Date.parse(row.startedAt), Date.now()) }}</span>
        </div>
      </div>
      <RowSkeleton v-if="isLooking && rows.length === 0" label="Asking GitHub" />
      <div v-else-if="rows.length === 0 && problems.size === 0" class="nothing">
        <CheckCircle :size="24" aria-hidden="true" />
        <p>{{ query.trim() ? `Nothing matches “${query.trim()}”.` : noRunsText(which) }}</p>
      </div>
      <p v-for="text in problems" :key="text" class="note problem">{{ text }}</p>
    </div>

    <footer class="footer">
      <span class="hint" />
      <span class="keys" aria-hidden="true">
        <span><kbd>↑</kbd><kbd>↓</kbd> Choose</span>
        <span><kbd>↵</kbd> Read</span>
        <span><kbd>⇧↵</kbd> On GitHub</span>
      </span>
    </footer>
  </section>
</template>

<style scoped src="../../ui/list-page.css"></style>
<style scoped src="../../ui/rich-rows.css"></style>
<style scoped>
.page {
  width: 100%;
  padding-top: var(--space-3);
}

.top {
  display: flex;
  flex: none;
  align-items: center;
  gap: var(--space-3);
  padding-right: var(--space-3);
}

.search {
  flex: 1;
  min-width: 0;
}

.took {
  flex: none;
  color: var(--text-tertiary);
  font-size: 12px;
  font-variant-numeric: tabular-nums;
}

.age {
  min-width: 28px;
  text-align: right;
}
</style>
