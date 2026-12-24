<script setup lang="ts">
import { computed, onActivated, onMounted, shallowRef, useId, useTemplateRef, watch } from "vue";
import { Magnifier } from "reicon-vue";
import { shortAge } from "../../lib/age";
import { hasMainModifier, shortcutLabel } from "../../lib/platform";
import ChoiceGroup from "../../ui/ChoiceGroup.vue";
import type { ItemKind, Which } from "../git/github-api";
import { useGithubStore } from "../git/github-store";
import { baseName, useProjectStore } from "../project/project-store";
import ItemMark from "./ItemMark.vue";
import { useItemsStore, type ProjectItem } from "./items-store";

/** The pull requests or the issues of all projects. */
const { kind, opening, problem } = defineProps<{
  kind: ItemKind;
  /** The address of the one that a chat is made for. */
  opening: string | null;
  problem: string;
}>();
const emit = defineEmits<{ show: [item: ProjectItem]; begin: [item: ProjectItem]; leave: [] }>();

const store = useItemsStore();
const projects = useProjectStore();
const github = useGithubStore();
const id = useId();
const field = useTemplateRef<HTMLInputElement>("field");
const list = useTemplateRef<HTMLElement>("list");

const WHICH = [
  { value: "mine", label: "For you" },
  { value: "open", label: "Open" },
  { value: "closed", label: "Closed" },
] as const;
const which = shallowRef<Which>("mine");
const WHYS = {
  review: { text: "Asks for your review", tone: "" },
  failed: { text: "Checks failed", tone: "bad" },
  conflicts: { text: "Has conflicts", tone: "warn" },
  changes: { text: "Changes requested", tone: "warn" },
};

const nameOf = (path: string) => projects.projects.find((project) => project.path === path)?.name ?? baseName(path);
const found = computed(() => store.listOf(kind, which.value));
const query = shallowRef("");
const rows = computed(() => {
  const words = query.value.toLowerCase().split(/\s+/).filter(Boolean);
  return found.value.items.filter(({ title, number, author, labels, project }) => {
    const text = `${title} #${number} ${author} ${labels.join(" ")} ${nameOf(project)}`.toLowerCase();
    return words.every((word) => text.includes(word));
  });
});

/** An address and not a position, because answers that come later add rows above it. */
const activeUrl = shallowRef("");
const activeIndex = computed(() =>
  Math.max(
    0,
    rows.value.findIndex(({ url }) => url === activeUrl.value),
  ),
);
watch([query, which], () => (activeUrl.value = ""));
watch(
  activeIndex,
  (index) => {
    // The first one also shows the name of its project.
    if (index === 0) list.value?.scrollTo({ top: 0 });
    else list.value?.querySelector("[aria-selected=true]")?.scrollIntoView({ block: "nearest" });
  },
  { flush: "post" },
);

const emptyText = computed(() => {
  const name = kind === "issue" ? "issues" : "pull requests";
  if (query.value.trim()) return `Nothing matches “${query.value.trim()}”.`;
  if (which.value !== "mine") return `Your projects have no ${which.value} ${name}.`;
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

watch([() => kind, which], () => store.look(kind, which.value), { immediate: true });
const focus = () => field.value?.focus({ preventScroll: true });
onMounted(focus);
// It comes back from the page of one.
onActivated(() => {
  void store.look(kind, which.value);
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
      <template v-for="(row, i) in rows" :key="row.url">
        <p v-if="row.project !== rows[i - 1]?.project" class="project" role="presentation">{{ nameOf(row.project) }}</p>
        <div
          :id="`${id}-${i}`"
          class="entry"
          :class="{ active: i === activeIndex }"
          role="option"
          :aria-selected="i === activeIndex"
          :title="row.title"
          @mousemove="activeUrl = row.url"
          @click="emit('show', row)"
        >
          <ItemMark :item="row" />
          <span class="title">{{ row.title }}</span>
          <span v-if="row.why" class="about" :class="WHYS[row.why].tone">{{ WHYS[row.why].text }}</span>
          <span v-else-if="row.state === 'draft'" class="about">Draft</span>
          <span v-else-if="row.labels.length > 0" class="about">{{ row.labels.slice(0, 2).join(", ") }}</span>
          <span class="number">#{{ row.number }}</span>
          <span class="age">{{
            opening === row.url ? "Opening…" : shortAge(Date.parse(row.updatedAt), Date.now())
          }}</span>
        </div>
      </template>
      <p v-if="found.isLooking && rows.length === 0" class="note" role="status">Asking GitHub…</p>
      <p v-else-if="rows.length === 0" class="note">{{ emptyText }}</p>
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

.project {
  margin: 0;
  padding: var(--space-4) var(--space-3) var(--space-1);
  color: var(--text-tertiary);
  font-size: 12px;
}

.project:first-child {
  padding-top: var(--space-2);
}

.about,
.number {
  flex: none;
  color: var(--text-tertiary);
  font-size: 12px;
}

.about {
  max-width: 30%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.about.bad {
  color: var(--text-danger);
}

.about.warn {
  color: var(--text-warning);
}

.number {
  min-width: 40px;
  font-variant-numeric: tabular-nums;
  text-align: right;
}

.age {
  min-width: 28px;
  text-align: right;
}
</style>
