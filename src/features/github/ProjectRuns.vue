<script setup lang="ts">
import { computed, shallowRef, watch } from "vue";
import { shortAge } from "../../lib/age";
import ChoiceGroup from "../../ui/ChoiceGroup.vue";
import SessionList from "../../ui/SessionList.vue";
import RunMark from "./RunMark.vue";
import RunPage from "./RunPage.vue";
import { WHICH_RUNS, isActive, isOf, noRunsText, useRunsStore, type ProjectRun, type WhichRuns } from "./runs-store";
import { useLive } from "./use-live";

/** The last runs of GitHub Actions in one project, in the right sidebar. */
const { project, isVisible } = defineProps<{ project: string; isVisible: boolean }>();
const emit = defineEmits<{ chat: [] }>();

const store = useRunsStore();
const shown = shallowRef<ProjectRun | null>(null);
const which = shallowRef<WhichRuns>("all");
const found = computed(() => store.runsOf(project));
const byUrl = computed(() => new Map(found.value.runs.map((run) => [run.url, run])));
const items = computed(() =>
  found.value.runs
    .filter((run) => isOf(which.value, run))
    .map(({ url, title, workflow, startedAt }) => ({
      id: url,
      title: title === workflow ? title : `${title} · ${workflow}`,
      detail: shortAge(Date.parse(startedAt), Date.now()),
    })),
);
const emptyText = computed(() => {
  if (found.value.isLooking) return "Asking GitHub…";
  return found.value.problem ? "" : noRunsText(which.value);
});

watch(
  () => project,
  () => (shown.value = null),
);
// Also when the user comes back to it, for what a push started since.
watch([() => project, () => isVisible], () => isVisible && store.look(project), { immediate: true });
useLive(
  15_000,
  () => isVisible && !shown.value && found.value.runs.some(isActive),
  () => store.look(project),
);
</script>

<template>
  <RunPage
    v-if="shown"
    :key="shown.url"
    class="one"
    :run="shown"
    :is-visible="isVisible"
    @close="shown = null"
    @chat="emit('chat')"
  />
  <div v-else class="all">
    <SessionList
      class="items"
      title="Actions"
      :items="items"
      :active-id="null"
      :empty-text="emptyText"
      @select="shown = byUrl.get($event) ?? null"
    >
      <template #filter>
        <ChoiceGroup v-model="which" class="which" :options="WHICH_RUNS" label="Which ones" />
      </template>
      <template #icon="{ item }"><RunMark v-if="byUrl.get(item.id)" :state="byUrl.get(item.id)!.state" /></template>
      <template #detail="{ item }"
        ><span class="age">{{ item.detail }}</span></template
      >
    </SessionList>
    <p v-if="found.problem" class="problem" role="alert">{{ found.problem }}</p>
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

.age {
  flex: none;
  color: var(--text-tertiary);
  font-size: 12px;
  font-variant-numeric: tabular-nums;
}

.problem {
  margin: 0;
  padding-inline: var(--space-4);
  color: var(--text-danger);
  font-size: var(--text-small);
}
</style>
