<script setup lang="ts">
import { computed, shallowRef } from "vue";
import ChoiceGroup from "../../ui/ChoiceGroup.vue";
import ConfirmDialog from "../../ui/ConfirmDialog.vue";
import { useProjectStore } from "../project/project-store";
import { githubOf, type MergeMethod, type PullRequest } from "./github-api";
import { useGithubStore } from "./github-store";
import { usePublishStore } from "./publish-store";

/** Asks before a pull request is merged, and how. */
const { pullRequest } = defineProps<{ pullRequest: PullRequest }>();
const emit = defineEmits<{ close: [] }>();

const { folder } = useProjectStore();
const github = useGithubStore();
const { textOf } = usePublishStore();

const LABELS: Record<MergeMethod, string> = { squash: "One commit", merge: "All commits", rebase: "Rebase" };
const allowed = shallowRef<MergeMethod[]>([]);
const method = shallowRef<MergeMethod>("squash");
const options = computed(() => allowed.value.map((value) => ({ value, label: LABELS[value] })));
const problem = shallowRef("");
const isMerging = shallowRef(false);

async function begin() {
  if (!folder) return;
  try {
    allowed.value = await githubOf(folder).methods();
    method.value = allowed.value[0] ?? "squash";
  } catch (reason) {
    problem.value = textOf(reason);
  }
}
void begin();

async function merge() {
  if (!folder || isMerging.value || allowed.value.length === 0) return;
  isMerging.value = true;
  problem.value = "";
  try {
    await githubOf(folder).merge(pullRequest.number, method.value, pullRequest.commit);
    void github.look();
    emit("close");
  } catch (reason) {
    problem.value = textOf(reason);
  } finally {
    isMerging.value = false;
  }
}
</script>

<template>
  <ConfirmDialog
    :title="`Merge #${pullRequest.number} into “${pullRequest.base}”?`"
    :confirm-label="isMerging ? 'Merging…' : 'Merge'"
    @confirm="merge"
    @cancel="emit('close')"
  >
    <div class="form">
      <p class="text">{{ pullRequest.title }}. This cannot be taken back here. The branch stays.</p>
      <ChoiceGroup v-if="options.length > 1" v-model="method" :options="options" label="How to merge" />
      <p v-if="problem" class="problem" role="alert">{{ problem }}</p>
    </div>
  </ConfirmDialog>
</template>

<style scoped src="./dialog-form.css"></style>
