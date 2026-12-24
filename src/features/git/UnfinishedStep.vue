<script setup lang="ts">
import { computed, shallowRef } from "vue";
import Button from "../../ui/Button.vue";
import ConfirmDialog from "../../ui/ConfirmDialog.vue";
import { UNFINISHED, type Sync } from "./publish-api";
import { usePublishStore } from "./publish-store";

/** A merge or a rebase that stopped. It stands in the place of the commit, because nothing else can be committed. */
const { what, conflicts } = defineProps<{ what: NonNullable<Sync["unfinished"]>; conflicts: Sync["conflicts"] }>();
/** A message for the agent. The user sends it. */
const emit = defineEmits<{ ask: [text: string] }>();

const publish = usePublishStore();
const name = computed(() => UNFINISHED[what]);
const open = computed(() => conflicts.filter(({ hasMarks }) => hasMarks));
const files = (count: number, one: string, more: string) => (count === 1 ? `1 file ${one}` : `${count} files ${more}`);
const about = computed(() => {
  if (open.value.length > 0) return `${files(open.value.length, "has", "have")} conflicts to resolve.`;
  if (conflicts.length === 0) return "No file has a conflict any more.";
  return `${files(conflicts.length, "had", "had")} conflicts. Look at them first: they are taken as they are now.`;
});

const isCancelling = shallowRef(false);
function cancel() {
  isCancelling.value = false;
  void publish.cancelUnfinished(name.value);
}

function ask() {
  const paths = open.value.map(({ path }) => `- ${path}`).join("\n");
  emit(
    "ask",
    `A ${name.value} stopped, because these files have conflicts. Resolve them so that the work of both sides stays, and remove the marks of Git. Tell me where you had to choose. Do not commit, continue or cancel the ${name.value}. I do that.\n\n${paths}`,
  );
}
</script>

<template>
  <section class="unfinished" :aria-label="`Unfinished ${name}`">
    <h3 class="title">The {{ name }} is not finished</h3>
    <p class="about">{{ about }}</p>
    <Button v-if="open.length > 0" variant="primary" @click="ask">Ask the agent to resolve</Button>
    <Button v-else variant="primary" :disabled="publish.work.doing !== null" @click="publish.finish(name)">
      {{ publish.work.doing ?? `Finish the ${name}` }}
    </Button>
    <Button :disabled="publish.work.doing !== null" @click="isCancelling = true">Cancel the {{ name }}</Button>
    <ConfirmDialog
      v-if="isCancelling"
      :title="`Cancel the ${name}?`"
      :confirm-label="`Cancel the ${name}`"
      cancel-label="Go on"
      is-danger
      @confirm="cancel"
      @cancel="isCancelling = false"
    >
      What was resolved in the files since then is lost. The branch goes back to how it was before the {{ name }}.
    </ConfirmDialog>
  </section>
</template>

<style scoped>
.unfinished {
  --control-size: 30px;
  --hit-target: 30px;
  display: grid;
  gap: var(--space-2);
}

.title,
.about {
  margin: 0;
  padding-inline: var(--space-2);
  font-size: inherit;
}

.title {
  font-weight: 600;
}

.about {
  margin-bottom: var(--space-1);
  color: var(--text-tertiary);
  font-size: 12px;
  line-height: 17px;
}
</style>
