<script setup lang="ts">
import { onMounted, shallowRef, useTemplateRef } from "vue";
import Button from "../../ui/Button.vue";
import { useProjectStore } from "../project/project-store";
import CommitStep from "./CommitStep.vue";
import { publishOf, type Sync, type Way } from "./publish-api";
import { usePublishStore } from "./publish-store";

/** Both sides have new commits. The merge comes first, because it changes no commit. */
const { branch, sync } = defineProps<{ branch: string; sync: Sync }>();
const emit = defineEmits<{ join: [way: Way]; back: [] }>();

const { folder } = useProjectStore();
const { textOf } = usePublishStore();
/** Why a rebase is not offered. Null until Git has looked. */
const problem = shallowRef<string | null>(null);

async function look() {
  if (folder) problem.value = (await publishOf(folder).rebaseProblem(branch)) ?? "";
}
look().catch((reason) => (problem.value = textOf(reason)));

const merge = useTemplateRef<InstanceType<typeof Button>>("merge");
onMounted(() => (merge.value?.$el as HTMLElement | undefined)?.focus());
</script>

<template>
  <CommitStep title="Both sides have new commits" @back="emit('back')">
    <p class="about">
      {{ sync.behind }} on the server, {{ sync.ahead }} here. Nothing on the server is overwritten, and no forced push
      is needed after it.
    </p>
    <Button ref="merge" variant="primary" @click="emit('join', 'merge')">Merge</Button>
    <p class="about">Keeps all commits as they are and adds one that joins them.</p>
    <Button :disabled="problem !== ''" @click="emit('join', 'rebase')">Rebase</Button>
    <p class="about">{{ problem || "Makes your commits again on top of the new ones, in one line." }}</p>
  </CommitStep>
</template>
