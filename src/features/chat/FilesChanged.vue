<script setup lang="ts">
import { computed, shallowRef, watch } from "vue";
import { ChevronRight } from "reicon-vue";
import LineCount from "../changes/LineCount.vue";
import { gitOf, type Change } from "../project/git-api";
import FileDiff from "./FileDiff.vue";
import type { ChangedFiles } from "./conversation";

/** The files that one reply changed, with their diffs. */
const { files } = defineProps<{ files: ChangedFiles }>();

const lines = computed(() => ({ added: files.added ?? null, removed: files.removed ?? null }));
const count = computed(() => (files.paths.length === 1 ? "1 file" : `${files.paths.length} files`));

const isOpen = shallowRef(false);
const note = shallowRef("");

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
</script>

<template>
  <div class="changed">
    <button type="button" class="summary" :aria-expanded="isOpen" @click="isOpen = !isOpen">
      Changed {{ count }}
      <LineCount :change="lines" />
      <ChevronRight class="chevron" :size="14" aria-hidden="true" />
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

.summary:hover {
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
  min-width: 0; /* Else the longest line of a diff makes the whole chat wider. */
  margin: var(--space-1) 0 0;
  padding: 0;
  list-style: none;
}

.summary {
  padding: 0;
  border: 0;
  border-radius: var(--radius-small);
  background: none;
  color: inherit;
  font: inherit;
}

.note {
  flex-basis: 100%;
}
</style>
