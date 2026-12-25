<script setup lang="ts">
import { computed, shallowRef, watch } from "vue";
import ChoiceGroup from "../../ui/ChoiceGroup.vue";
import SessionList from "../../ui/SessionList.vue";
import type { ItemKind } from "../git/github-api";
import { useOpeningStore } from "../git/opening-store";
import { beginChat, type Work } from "./begin-chat";
import ItemMark from "./ItemMark.vue";
import ItemPage from "./ItemPage.vue";
import { useItemsStore, type ProjectItem } from "./items-store";

/** The open pull requests and issues of one project, in the right sidebar. */
const { project } = defineProps<{ project: string }>();
const emit = defineEmits<{ chat: [] }>();

const TABS = [
  { value: "pullRequest", label: "Pull requests" },
  { value: "issue", label: "Issues" },
] as const;

const store = useItemsStore();
const kind = shallowRef<ItemKind>("pullRequest");
const shown = shallowRef<ProjectItem | null>(null);
const found = computed(() => store.listOf(kind.value, "open", project));
const byUrl = computed(() => new Map(found.value.items.map((item) => [item.url, item])));
const items = computed(() =>
  found.value.items.map(({ url, title, number }) => ({ id: url, title: `${title} #${number}` })),
);
const title = computed(() => (kind.value === "issue" ? "Issues" : "Pull requests"));
const emptyText = computed(() => {
  if (found.value.isLooking) return "Asking GitHub…";
  if (found.value.problems.length > 0) return "";
  return `This project has no open ${title.value.toLowerCase()}.`;
});
watch([kind, () => project], () => void store.look(kind.value, "open", project), { immediate: true });

const opening = useOpeningStore();
const isOpening = ({ project, number }: ProjectItem) =>
  opening.now?.project === project && opening.now.number === number;
const problem = computed(() =>
  opening.failed ? `#${opening.failed.number} did not open. ${opening.failed.reason}` : "",
);
async function begin(item: ProjectItem, work: Work) {
  if (await opening.run(item, () => beginChat(item, work))) emit("chat");
}

function show(item: ProjectItem | null) {
  shown.value = item;
  opening.failed = null;
}
</script>

<template>
  <ItemPage
    v-if="shown"
    :key="shown.url"
    class="one"
    :item="shown"
    :is-opening="isOpening(shown)"
    :problem="problem"
    @close="show(null)"
    @begin="begin(shown, $event)"
  />
  <div v-else class="all">
    <SessionList
      class="items"
      :title="title"
      :items="items"
      :active-id="null"
      :empty-text="emptyText"
      @select="show(byUrl.get($event) ?? null)"
    >
      <template #heading><ChoiceGroup v-model="kind" :options="TABS" label="Pull requests or issues" /></template>
      <template #icon="{ item }"><ItemMark v-if="byUrl.get(item.id)" :item="byUrl.get(item.id)!" /></template>
    </SessionList>
    <p v-for="text in found.problems" :key="text" class="problem" role="alert">{{ text }}</p>
  </div>
</template>

<style scoped>
.one {
  height: calc(100% - var(--space-4));
}

.all {
  display: flex;
  flex-direction: column;
  height: 100%;
}

.items {
  flex: 0 1 auto;
  min-height: 0;
}

.problem {
  margin: 0;
  padding-inline: var(--space-4);
  color: var(--text-danger);
  font-size: var(--text-small);
}
</style>
