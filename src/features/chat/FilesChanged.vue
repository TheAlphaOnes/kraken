<script setup lang="ts">
import { computed, inject, shallowRef } from "vue";
import { ChevronRight } from "reicon-vue";
import { OPEN_LOCAL } from "../../ui/markdown/local-links";
import { gitOf, type Earlier } from "../project/git-api";
import type { ChangedFiles } from "./conversation";

/** The files that one reply changed, with a way back. */
const { files } = defineProps<{ files: ChangedFiles }>();

const open = inject(OPEN_LOCAL, null);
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
      <ChevronRight class="chevron" :size="14" aria-hidden="true" />
    </button>
    <button type="button" class="action" :disabled="isBusy" @click="undone ? redo() : undo()">
      {{ undone ? "Bring them back" : "Undo" }}
    </button>
    <span v-if="note" class="note" role="status">{{ note }}</span>
    <ul v-if="isOpen" class="list">
      <li v-for="path in files.paths" :key="path">
        <button type="button" class="path" :title="path" @click="open?.(path)">{{ path }}</button>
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
  max-height: 240px;
  margin: var(--space-1) 0 0;
  padding: 0;
  overflow-y: auto;
  list-style: none;
}

.summary,
.path,
.action {
  padding: 0;
  border: 0;
  border-radius: var(--radius-small);
  background: none;
  color: inherit;
  font: inherit;
}

.path {
  max-width: 100%;
  overflow: hidden;
  font: 12px/22px var(--font-mono);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.path:hover {
  color: var(--accent-text);
}

.action {
  color: var(--accent-text);
}

.note {
  flex-basis: 100%;
}
</style>
