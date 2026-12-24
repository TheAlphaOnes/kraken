<script setup lang="ts">
import { computed, shallowRef } from "vue";
import Button from "../../ui/Button.vue";
import { gitOf } from "../project/git-api";
import { useProjectStore } from "../project/project-store";
import CommitStep from "./CommitStep.vue";
import { branchNameOf } from "./branch-name";

/** Before something goes to the main branch. The new branch comes first, because it is the safe one. */
const { branch, message } = defineProps<{ branch: string; message: string }>();
/** With a name, a new branch is made first. */
const emit = defineEmits<{ push: [newBranch?: string]; back: [] }>();

const { folder } = useProjectStore();
const name = shallowRef(branchNameOf(message));
const wanted = computed(() => name.value.trim());

/** Without a message, the last commit says what the branch is about. */
async function suggest() {
  if (name.value || !folder) return;
  const [last] = await gitOf(folder).commits();
  name.value ||= branchNameOf(last?.subject ?? "");
}
// It is only a suggestion. The user can write a name.
suggest().catch(() => {});
</script>

<template>
  <CommitStep :title="`“${branch}” is the main branch`" @back="emit('back')">
    <p class="about">A branch of its own lets others look first.</p>
    <label class="label">
      New branch
      <input
        v-model="name"
        class="field"
        type="text"
        autocomplete="off"
        autocapitalize="off"
        spellcheck="false"
        @keydown.enter.prevent="wanted && emit('push', wanted)"
      />
    </label>
    <Button variant="primary" :disabled="!wanted" @click="emit('push', wanted)">Push to the new branch</Button>
    <Button @click="emit('push')">Push to {{ branch }}</Button>
  </CommitStep>
</template>
