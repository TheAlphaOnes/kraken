<script setup lang="ts">
import { computed, shallowRef, watch } from "vue";
import ChoiceGroup from "../../ui/ChoiceGroup.vue";
import SessionList from "../../ui/SessionList.vue";
import type { ItemKind, Which } from "../git/github-api";
import { useOpeningStore } from "../git/opening-store";
import { beginChat, type Work } from "./begin-chat";
import ItemMark from "./ItemMark.vue";
import ItemPage from "./ItemPage.vue";
import { WHICH, useItemsStore, type ProjectItem } from "./items-store";

/** The pull requests, or the issues, of one project, in the right sidebar. */
const { project, kind } = defineProps<{ project: string; kind: ItemKind }>();
const emit = defineEmits<{ chat: [] }>();

const store = useItemsStore();
const shown = shallowRef<ProjectItem | null>(null);
const which = shallowRef<Which>("open");
const found = computed(() => store.listOf(kind, which.value, project));
const byUrl = computed(() => new Map(found.value.items.map((item) => [item.url, item])));
const items = computed(() =>
  found.value.items.map(({ url, title, number }) => ({ id: url, title: `${title} #${number}` })),
);
const title = computed(() => (kind === "issue" ? "Issues" : "Pull requests"));
const emptyText = computed(() => {
  if (found.value.isLooking) return "Asking GitHub…";
  if (found.value.problems.length > 0) return "";
  const name = title.value.toLowerCase();
  if (which.value === "mine") return `No open ${name} of this project have to do with you.`;
  return `This project has no ${which.value} ${name}.`;
});
watch([() => kind, () => project, which], () => void store.look(kind, which.value, project), { immediate: true });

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
watch(
  () => store.wanted,
  (wanted) => {
    if (wanted?.project !== project || wanted.kind !== kind) return;
    show(wanted);
    store.wanted = null;
  },
  { immediate: true },
);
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
      <template #filter>
        <ChoiceGroup v-model="which" class="which" :options="WHICH" label="Which ones" />
      </template>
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

.which {
  margin: 0 var(--space-3) var(--space-2);
}

.which :deep(.option) {
  flex: 1;
  justify-content: center;
  padding-inline: var(--space-1);
}

.problem {
  margin: 0;
  padding-inline: var(--space-4);
  color: var(--text-danger);
  font-size: var(--text-small);
}
</style>
