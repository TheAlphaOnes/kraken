<script setup lang="ts">
import { computed, nextTick, onMounted, shallowRef, useTemplateRef } from "vue";
import {
  SearchQuery,
  closeSearchPanel,
  findNext,
  findPrevious,
  getSearchQuery,
  replaceAll,
  replaceNext,
  setSearchQuery,
} from "@codemirror/search";
import type { EditorState } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import { ChevronDown, ChevronRight, ChevronUp, X } from "reicon-vue";
import Button from "../../ui/Button.vue";
import IconButton from "../../ui/IconButton.vue";
import SearchOptions, { type TextQuery } from "../../ui/SearchOptions.vue";

/** Find and replace in the open file. CodeMirror does the work and marks the matches. */
const { view, state } = defineProps<{ view: EditorView; state: EditorState }>();

/** Counting more would make a large file slow. */
const MOST_COUNTED = 1000;

const field = useTemplateRef<HTMLInputElement>("field");
const replacement = useTemplateRef<HTMLInputElement>("replacement");
const replaces = defineModel<boolean>("replaces", { required: true });

const search = computed(() => getSearchQuery(state));
const query = computed<TextQuery>({
  get: () => ({
    text: search.value.search,
    matchesCase: search.value.caseSensitive,
    wholeWord: search.value.wholeWord,
    isPattern: search.value.regexp,
  }),
  set: (next) => change(next, search.value.replace),
});

/** Where the search started, so that more letters do not walk through the file. */
const start = shallowRef(view.state.selection.main.from);

function change(next: TextQuery, replace: string) {
  const search = new SearchQuery({
    search: next.text,
    caseSensitive: next.matchesCase,
    wholeWord: next.wholeWord,
    regexp: next.isPattern,
    // What is written is what is found, except in a pattern.
    literal: !next.isPattern,
    replace,
  });
  view.dispatch({ effects: setSearchQuery.of(search) });
  if (!search.valid) return;
  view.dispatch({ selection: { anchor: Math.min(start.value, view.state.doc.length) } });
  findNext(view);
}

const matches = computed(() => {
  const { main } = state.selection;
  let total = 0;
  let current = 0;
  if (search.value.valid) {
    const cursor = search.value.getCursor(state);
    for (let next = cursor.next(); !next.done && total < MOST_COUNTED; next = cursor.next()) {
      total++;
      if (next.value.from === main.from && next.value.to === main.to) current = total;
    }
  }
  return { total, current };
});
const count = computed(() => {
  if (!query.value.text) return "";
  if (!search.value.valid) return "Not valid";
  const { total, current } = matches.value;
  if (total === 0) return "No results";
  const all = total === MOST_COUNTED ? `${total}+` : total;
  return current ? `${current} of ${all}` : `${all}`;
});

function go(step: typeof findNext) {
  step(view);
  start.value = view.state.selection.main.from;
}

function close() {
  closeSearchPanel(view);
  view.focus();
}

async function toggleReplace() {
  replaces.value = !replaces.value;
  await nextTick();
  (replaces.value ? replacement : field).value?.focus();
}

function focus() {
  start.value = view.state.selection.main.from;
  field.value?.focus();
  field.value?.select();
}
onMounted(focus);
defineExpose({ focus });
</script>

<template>
  <form class="find" role="search" @submit.prevent @keydown.esc.stop.prevent="close">
    <IconButton
      small
      class="fold"
      :class="{ open: replaces }"
      :icon="ChevronRight"
      :label="replaces ? 'Hide replace' : 'Replace'"
      :aria-expanded="replaces"
      @click="toggleReplace"
    />
    <label class="box">
      <input
        ref="field"
        class="field"
        type="text"
        placeholder="Find"
        aria-label="Find"
        autocomplete="off"
        autocapitalize="off"
        spellcheck="false"
        :value="query.text"
        @input="query = { ...query, text: ($event.target as HTMLInputElement).value }"
        @keydown.enter.exact.prevent="go(findNext)"
        @keydown.shift.enter.prevent="go(findPrevious)"
      />
      <SearchOptions v-model="query" />
    </label>
    <span class="end">
      <span class="count" role="status">{{ count }}</span>
      <IconButton
        small
        :icon="ChevronUp"
        label="Previous match"
        shortcut="Shift+Enter"
        :disabled="matches.total === 0"
        @click="go(findPrevious)"
      />
      <IconButton
        small
        :icon="ChevronDown"
        label="Next match"
        shortcut="Enter"
        :disabled="matches.total === 0"
        @click="go(findNext)"
      />
      <IconButton small :icon="X" label="Close" shortcut="Esc" @click="close" />
    </span>
    <template v-if="replaces">
      <label class="box second">
        <input
          ref="replacement"
          class="field"
          type="text"
          placeholder="Replace with"
          aria-label="Replace with"
          autocomplete="off"
          autocapitalize="off"
          spellcheck="false"
          :value="search.replace"
          @change="change(query, ($event.target as HTMLInputElement).value)"
          @keydown.enter.prevent="(change(query, ($event.target as HTMLInputElement).value), replaceNext(view))"
        />
      </label>
      <span class="end">
        <Button class="replace" :disabled="matches.total === 0" @click="replaceNext(view)">Replace</Button>
        <Button class="replace" :disabled="matches.total === 0" @click="replaceAll(view)">All</Button>
      </span>
    </template>
  </form>
</template>

<style scoped>
.find {
  display: grid;
  grid-template-columns: auto minmax(120px, 260px) auto;
  align-items: center;
  gap: 6px;
  padding: 6px;
  border-radius: var(--radius-large);
  background: var(--bg-raised);
  box-shadow: var(--shadow-overlay);
  color: var(--text-primary);
  font-size: var(--text-small);
}

.fold :deep(svg) {
  transition: transform var(--duration-fast) var(--ease-out);
}

.fold.open :deep(svg) {
  transform: rotate(90deg);
}

.box {
  display: flex;
  align-items: center;
  gap: var(--space-1);
  height: 28px;
  padding: 0 3px 0 var(--space-2);
  border-radius: var(--radius-small);
  background: var(--bg-hover);
}

.box:focus-within {
  background: var(--bg-selected);
}

.second {
  grid-column: 2;
}

.field {
  flex: 1;
  min-width: 0;
  padding: 0;
  border: 0;
  outline: none;
  background: none;
  color: inherit;
  font: inherit;
}

.field::placeholder {
  color: var(--text-tertiary);
}

.end {
  display: flex;
  align-items: center;
  gap: 2px;
}

/* A fixed place, so that the buttons do not move with the number. */
.count {
  min-width: 72px;
  padding-inline: var(--space-1);
  color: var(--text-secondary);
  font-size: 12px;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.replace {
  --control-size: 28px;
  --hit-target: 28px;
  margin-right: 4px;
}
</style>
