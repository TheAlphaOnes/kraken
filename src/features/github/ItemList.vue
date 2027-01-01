<script setup lang="ts">
import { computed, onActivated, onMounted, shallowRef, useId, useTemplateRef, watch } from "vue";
import { CheckCircle, Magnifier } from "reicon-vue";
import { shortAge } from "../../lib/age";
import { hasMainModifier, shortcutLabel } from "../../lib/platform";
import ChoiceGroup from "../../ui/ChoiceGroup.vue";
import { inGroups } from "../../ui/list-groups";
import RowSkeleton from "../../ui/RowSkeleton.vue";
import type { ItemKind, Which } from "../git/github-api";
import { useGithubStore } from "../git/github-store";
import { baseName, useProjectStore } from "../project/project-store";
import { WORK_LABELS, workOf } from "./begin-chat";
import ItemMark from "./ItemMark.vue";
import { WHICH, useItemsStore, type ProjectItem } from "./items-store";

/** The pull requests or the issues of one project, or of all. */
const { kind, only, isOpening, problem } = defineProps<{
  kind: ItemKind;
  /** The path of a project. */
  only?: string;
  /** A chat is made for it. */
  isOpening: (item: ProjectItem) => boolean;
  problem: string;
}>();
const emit = defineEmits<{ show: [item: ProjectItem]; begin: [item: ProjectItem]; leave: [] }>();

const store = useItemsStore();
const projects = useProjectStore();
const github = useGithubStore();
const id = useId();
const field = useTemplateRef<HTMLInputElement>("field");
const list = useTemplateRef<HTMLElement>("list");

const which = shallowRef<Which>("mine");
const WHYS = {
  review: { text: "Asks for your review", tone: "good" },
  failed: { text: "Checks failed", tone: "bad" },
  conflicts: { text: "Has conflicts", tone: "warn" },
  changes: { text: "Changes requested", tone: "warn" },
};

const nameOf = (path: string) => projects.projects.find((project) => project.path === path)?.name ?? baseName(path);
const found = computed(() => store.listOf(kind, which.value, only));
const query = shallowRef("");
/** Pull requests that have to do with the user stand in the order of what they need, all others by project. */
const isSorted = computed(() => kind === "pullRequest" && which.value === "mine");
const NEEDS = ["Needs you", "Going on", "Drafts"] as const;
function groupOf({ why, state, project }: ProjectItem): string {
  // The name of the only project stands above the list.
  if (!isSorted.value) return only ? "" : nameOf(project);
  return NEEDS[why ? 0 : state === "draft" ? 2 : 1];
}
const rows = computed(() => {
  const words = query.value.toLowerCase().split(/\s+/).filter(Boolean);
  const matching = found.value.items.filter(({ title, number, author, labels, project }) => {
    const text = `${title} #${number} ${author} ${labels.join(" ")} ${nameOf(project)}`.toLowerCase();
    return words.every((word) => text.includes(word));
  });
  const all = matching.map((item) => ({ ...item, group: groupOf(item) }));
  return isSorted.value ? NEEDS.flatMap((need) => all.filter(({ group }) => group === need)) : all;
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

const emptyText = computed(() => {
  const name = kind === "issue" ? "issues" : "pull requests";
  if (query.value.trim()) return `Nothing matches “${query.value.trim()}”.`;
  if (which.value !== "mine")
    return `${only ? `${nameOf(only)} has` : "Your projects have"} no ${which.value} ${name}.`;
  return kind === "issue"
    ? "No open issue has to do with you. Those that you wrote, that are yours or that name you show here."
    : "No pull request waits for you. Your own and those that ask for your review show here.";
});

function handleKey(event: KeyboardEvent) {
  if (event.isComposing) return;
  const { length } = rows.value;
  const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
  const row = rows.value[activeIndex.value];
  if (step !== 0 && length > 0) activeUrl.value = rows.value[(activeIndex.value + step + length) % length].url;
  else if (event.key === "Enter" && row && hasMainModifier(event)) emit("begin", row);
  else if (event.key === "Enter" && row && event.shiftKey) void github.openPage(row.url);
  else if (event.key === "Enter" && row) emit("show", row);
  else if (event.key === "Escape" && query.value) query.value = "";
  else if (event.key === "Escape") emit("leave");
  else return;
  event.preventDefault();
}

watch([() => kind, which, () => only], () => store.look(kind, which.value, only), { immediate: true });
const focus = () => field.value?.focus({ preventScroll: true });
onMounted(focus);
// It comes back from the page of one.
onActivated(() => {
  void store.look(kind, which.value, only);
  focus();
  list.value?.querySelector("[aria-selected=true]")?.scrollIntoView({ block: "nearest" });
});
</script>

<template>
  <section class="page" :aria-label="kind === 'issue' ? 'Issues' : 'Pull requests'">
    <div class="top">
      <label class="search">
        <Magnifier :size="16" aria-hidden="true" />
        <input
          ref="field"
          v-model="query"
          class="field"
          type="text"
          role="combobox"
          :placeholder="kind === 'issue' ? 'Search issues' : 'Search pull requests'"
          :aria-label="kind === 'issue' ? 'Search issues' : 'Search pull requests'"
          aria-expanded="true"
          :aria-controls="id"
          :aria-activedescendant="rows.length > 0 ? `${id}-${activeIndex}` : undefined"
          autocomplete="off"
          spellcheck="false"
          @keydown="handleKey"
        />
      </label>
      <ChoiceGroup v-model="which" :options="WHICH" label="Which ones" />
    </div>

    <p v-if="problem" class="note problem" role="alert">{{ problem }}</p>

    <!-- Pressing the mouse here must not take the focus out of the search. -->
    <div :id="id" ref="list" class="list" role="listbox" aria-label="Found" @mousedown.prevent>
      <div v-for="group in groups" :key="group.title" role="group" :aria-label="group.title || undefined">
        <p v-if="group.title" class="group-name" role="presentation">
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
          <ItemMark :item="row" />
          <span class="lines">
            <span class="title">{{ row.title }}</span>
            <span class="second">
              <span v-if="row.why" :class="WHYS[row.why].tone">{{ WHYS[row.why].text }}</span>
              <span v-if="isSorted && !only" class="long">{{ nameOf(row.project) }}</span>
              <span class="number">#{{ row.number }}</span>
              <span v-if="row.author" class="long">{{ row.author }}</span>
              <span v-for="label in row.labels.slice(0, 3)" :key="label" class="tag">{{ label }}</span>
            </span>
          </span>
          <span class="end">
            <button type="button" class="go" tabindex="-1" :disabled="isOpening(row)" @click.stop="emit('begin', row)">
              {{ isOpening(row) ? "Opening…" : WORK_LABELS[workOf(row)] }}
            </button>
            <span class="age">{{ shortAge(Date.parse(row.updatedAt), Date.now()) }}</span>
          </span>
        </div>
      </div>
      <RowSkeleton v-if="found.isLooking && rows.length === 0" label="Asking GitHub" />
      <div v-else-if="rows.length === 0 && found.problems.length === 0" class="nothing">
        <CheckCircle :size="24" aria-hidden="true" />
        <p>{{ emptyText }}</p>
      </div>
      <p v-for="text in found.problems" :key="text" class="note problem">{{ text }}</p>
    </div>

    <footer class="footer">
      <span class="hint" />
      <span class="keys" aria-hidden="true">
        <span><kbd>↑</kbd><kbd>↓</kbd> Choose</span>
        <span><kbd>↵</kbd> Read</span>
        <span
          ><kbd>{{ shortcutLabel("↵") }}</kbd> Start a chat</span
        >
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

.number {
  font-variant-numeric: tabular-nums;
}
</style>
