<script setup lang="ts">
import { computed, shallowRef, watch } from "vue";
import { ChevronRight } from "reicon-vue";
import LineCount from "../changes/LineCount.vue";
import { gitOf, type Change, type Earlier } from "../project/git-api";
import FileDiff from "./FileDiff.vue";
import type { ChangedFiles } from "./conversation";

/** The files that one reply changed, with their diffs and a way back. */
const { files, isWorking } = defineProps<{
  files: ChangedFiles;
  /** More can follow, so there is nothing to undo yet. */
  isWorking: boolean;
}>();

const lines = computed(() => ({ added: files.added ?? null, removed: files.removed ?? null }));
const count = computed(() => (files.paths.length === 1 ? "1 file" : `${files.paths.length} files`));

/** Set after an undo, to take that back too. */
const undone = shallowRef<Earlier[] | null>(null);
const isOpen = shallowRef(false);
const isBusy = shallowRef(false);
const note = shallowRef("");

async function run(action: () => Promise<void>) {
  isBusy.value = true;
  note.value = "";
  try {
    await action();
  } catch (reason) {
    note.value = String(reason);
  } finally {
    isBusy.value = false;
  }
}

const changes = shallowRef<Change[]>([]);
const scope = computed(() =>
  files.after ? { type: "reply" as const, before: files.before, after: files.after } : null,
);
watch([isOpen, scope], async ([isOpen, wanted]) => {
  if (!isOpen || !wanted) return;
  try {
    const found = (await gitOf(files.place).changes(wanted)) ?? [];
    if (scope.value === wanted) changes.value = found;
  } catch (reason) {
    note.value = String(reason);
  }
});

const undo = () =>
  run(async () => {
    const git = gitOf(files.place);
    // Asked again, because the files can have changed since.
    const touched = await git.touched([{ before: files.before, after: files.after }]);
    if (touched.length === 0) {
      note.value = "They are already as before.";
      return;
    }
    const tree = await git.putBack(touched);
    undone.value = touched.map(({ path }) => ({ path, tree }));
  });

const redo = () =>
  run(async () => {
    if (undone.value) await gitOf(files.place).putBack(undone.value);
    undone.value = null;
  });
</script>

<template>
  <div class="changed">
    <button type="button" class="summary" :aria-expanded="isOpen" @click="isOpen = !isOpen">
      {{ undone ? `Undid the changes in ${count}` : `Changed ${count}` }}
      <LineCount v-if="!undone" :change="lines" />
      <ChevronRight class="chevron" :size="14" aria-hidden="true" />
    </button>
    <button v-if="!isWorking" type="button" class="action" :disabled="isBusy" @click="undone ? redo() : undo()">
      {{ undone ? "Bring them back" : "Undo" }}
    </button>
    <span v-if="note" class="note" role="status">{{ note }}</span>
    <ul v-if="isOpen" class="list">
      <li v-for="change in changes" :key="change.path">
        <FileDiff v-if="scope" :place="files.place" :change="change" :scope="scope" />
      </li>
    </ul>
  </div>
</template>

<style scoped>
.changed {
  display: flex;
  flex-wrap: wrap;
  align-items: start;
  column-gap: var(--space-3);
  color: var(--text-secondary);
  font-size: var(--text-small);
  user-select: none;
  -webkit-user-select: none;
}

.summary {
  display: flex;
  align-items: center;
  gap: var(--space-1);
}

.summary:hover,
.action:hover {
  color: var(--text-primary);
}

.chevron {
  transition: transform var(--duration-fast) var(--ease-out);
}

.summary[aria-expanded="true"] .chevron {
  transform: rotate(90deg);
}

.list {
  flex-basis: 100%;
  margin: var(--space-1) 0 0;
  padding: 0;
  list-style: none;
}

.summary,
.action {
  padding: 0;
  border: 0;
  border-radius: var(--radius-small);
  background: none;
  color: inherit;
  font: inherit;
}

.action {
  color: var(--accent-text);
}

.note {
  flex-basis: 100%;
}
</style>
