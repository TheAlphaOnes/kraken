<script setup lang="ts">
import { computed, shallowRef, watch } from "vue";
import ChoiceGroup from "../../ui/ChoiceGroup.vue";
import type { ItemKind } from "../git/github-api";
import { useOpeningStore } from "../git/opening-store";
import { beginChat, workOf, type Work } from "./begin-chat";
import ItemList from "./ItemList.vue";
import ItemPage from "./ItemPage.vue";
import type { ProjectItem } from "./items-store";
import RunList from "./RunList.vue";
import RunPage from "./RunPage.vue";
import type { ProjectRun } from "./runs-store";

/** The pull requests, the issues and the runs of GitHub Actions of all projects. Each one can become a chat. */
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

function show(item: ProjectItem | null) {
  shown.value = item;
  opening.failed = null;
}
</script>

<template>
  <div class="github">
    <header class="header">
      <h1 class="heading">GitHub</h1>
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
        :is-opening="isOpening"
        :problem="problem"
        @show="show"
        @begin="begin($event, workOf($event))"
        @leave="emit('chat')"
      />
      <RunList v-else-if="!shown && !shownRun" class="tab" @show="shownRun = $event" @leave="emit('chat')" />
    </KeepAlive>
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
  justify-content: space-between;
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
