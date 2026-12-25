<script setup lang="ts">
import { computed, inject, shallowRef, watch } from "vue";
import { ChevronRight, FileText } from "reicon-vue";
import CodeBlock from "../../ui/markdown/CodeBlock.vue";
import IconButton from "../../ui/IconButton.vue";
import { OPEN_LOCAL } from "../../ui/markdown/local-links";
import LineCount from "../changes/LineCount.vue";
import { readPatch } from "../changes/patch";
import { gitOf, type Change, type ReplyScope } from "../project/git-api";

/** One file that a reply changed. Its diff is read when it is opened. */
const { place, change, scope } = defineProps<{ place: string; change: Change; scope: ReplyScope }>();

const open = inject(OPEN_LOCAL, null);
const isOpen = shallowRef(false);
/** Null before it is read. */
const diff = shallowRef<string | null>(null);
const problem = shallowRef("");

const MARKS = { same: " ", added: "+", removed: "-" };
watch([isOpen, () => scope], async ([isOpen, wanted]) => {
  if (!isOpen) return;
  problem.value = "";
  try {
    const lines = readPatch(await gitOf(place).patch(change, wanted));
    if (scope !== wanted) return;
    // An empty line between the parts, in place of their numbers.
    diff.value = lines
      .map(({ kind, text, hunk }, i) => `${i > 0 && lines[i - 1].hunk !== hunk ? "\n" : ""}${MARKS[kind]}${text}`)
      .join("\n");
  } catch (reason) {
    problem.value = String(reason);
  }
});

const kind = computed(() => ({ added: "New", changed: "", removed: "Deleted" })[change.kind]);
</script>

<template>
  <div class="row">
    <button type="button" class="summary" :aria-expanded="isOpen" @click="isOpen = !isOpen">
      <ChevronRight class="chevron" :size="14" aria-hidden="true" />
      <span class="path" :title="change.path">{{ change.path }}</span>
      <span v-if="kind" class="kind">{{ kind }}</span>
      <LineCount :change="change" />
    </button>
    <IconButton
      v-if="open && change.kind !== 'removed'"
      class="open"
      small
      :icon="FileText"
      label="Open in the editor"
      @click="open(change.path)"
    />
  </div>
  <template v-if="isOpen">
    <p v-if="problem" class="note problem" role="alert">{{ problem }}</p>
    <div v-else-if="diff" class="diff"><CodeBlock :code="diff" language="diff" /></div>
    <p v-else-if="diff === ''" class="note">Nothing to show for this file.</p>
  </template>
</template>

<style scoped>
.row {
  display: flex;
  align-items: center;
  gap: var(--space-1);
  height: 26px;
}

.summary {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
  height: 100%;
  padding: 0;
  border: 0;
  border-radius: var(--radius-small);
  background: none;
  color: inherit;
  font: inherit;
}

.summary:hover {
  color: var(--text-primary);
}

.chevron {
  flex: none;
  opacity: 0.6;
  transition: transform var(--duration-fast) var(--ease-out);
}

.summary[aria-expanded="true"] .chevron {
  transform: rotate(90deg);
}

.path {
  overflow: hidden;
  font: 12px var(--font-mono);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.kind {
  color: var(--text-tertiary);
  font-size: 12px;
}

.open {
  opacity: 0;
}

.row:is(:hover, :focus-within) > .open {
  opacity: 1;
}

.diff {
  max-height: 320px;
  margin-block: var(--space-1) var(--space-2);
  overflow-y: auto;
  user-select: text;
  -webkit-user-select: text;
}

.note {
  margin: 0 0 var(--space-1) 20px;
  color: var(--text-tertiary);
}

.problem {
  color: var(--text-danger);
}
</style>
