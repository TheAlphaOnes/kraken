<script setup lang="ts">
import { storeToRefs } from "pinia";
import { computed, nextTick, shallowRef, useTemplateRef, watch } from "vue";
import { ArrowLeft, Magnifier } from "reicon-vue";
import FileIcon from "../../ui/file-icons/FileIcon.vue";
import IconButton from "../../ui/IconButton.vue";
import SearchOptions, { emptyQuery } from "../../ui/SearchOptions.vue";
import { filesOf, type Found, type Match } from "./api";
import { baseName, parentFolder, useProjectStore } from "./project-store";

/** Text in all files of the project, in the place of the file tree. */
const emit = defineEmits<{ open: [path: string, match: Match]; close: [] }>();

/** So that a fast writer does not start a search with each letter. */
const DELAY = 120;

const { folder, revision } = storeToRefs(useProjectStore());
const query = shallowRef(emptyQuery());
const found = shallowRef<Found | null>(null);
const problem = shallowRef<string | null>(null);
const field = useTemplateRef<HTMLInputElement>("field");
const list = useTemplateRef<HTMLElement>("list");

const count = computed(() => found.value?.files.reduce((sum, { matches }) => sum + matches.length, 0) ?? 0);
const summary = computed(() => {
  if (!found.value || count.value === 0) return "";
  const { files, isCut } = found.value;
  const results = `${count.value}${isCut ? "+" : ""} ${count.value === 1 ? "result" : "results"}`;
  return `${results} in ${files.length} ${files.length === 1 ? "file" : "files"}`;
});

/** A short search says nothing, so that the line does not flicker. */
const SLOW = 300;
const isSlow = shallowRef(false);

let last = 0;
async function search() {
  const mine = ++last;
  const place = folder.value;
  if (!place || !query.value.text) {
    found.value = null;
    problem.value = null;
    return;
  }
  const timer = window.setTimeout(() => mine === last && (isSlow.value = true), SLOW);
  try {
    const result = await filesOf(place).search(query.value);
    if (mine !== last) return;
    found.value = result;
    problem.value = null;
  } catch (reason) {
    if (mine === last) problem.value = String(reason);
  } finally {
    window.clearTimeout(timer);
    if (mine === last) isSlow.value = false;
  }
}

watch(folder, () => (found.value = null));
watch([query, folder, revision], (_, __, onCleanup) => {
  last++; // What is on its way is about older words.
  isSlow.value = false;
  const timer = window.setTimeout(search, DELAY);
  onCleanup(() => window.clearTimeout(timer));
});

const rows = () => [...(list.value?.querySelectorAll<HTMLElement>(".match") ?? [])];

/** The arrows go through the results, and from the first one back to the field. */
function handleKey(event: KeyboardEvent) {
  const all = rows();
  const index = all.indexOf(event.target as HTMLElement);
  if (event.key === "ArrowDown") all[index + 1]?.focus();
  else if (event.key === "ArrowUp" && index === 0) field.value?.focus();
  else if (event.key === "ArrowUp") all[index - 1]?.focus();
  else if (event.key === "Escape") emit("close");
  else return;
  event.preventDefault();
}

async function focus(text?: string) {
  if (text) query.value = { ...query.value, text };
  await nextTick();
  field.value?.focus();
  field.value?.select();
}
defineExpose({ focus });
</script>

<template>
  <section class="search" aria-label="Search in the project" @keydown="handleKey">
    <header class="header" data-tauri-drag-region>
      <IconButton small :icon="ArrowLeft" label="Back to the files" shortcut="Esc" @click="emit('close')" />
      <h2 class="title" data-tauri-drag-region>Search in the project</h2>
    </header>
    <label class="box">
      <Magnifier class="icon" :size="14" aria-hidden="true" />
      <input
        ref="field"
        class="field"
        type="text"
        placeholder="Text"
        aria-label="Text to find"
        autocomplete="off"
        autocapitalize="off"
        spellcheck="false"
        :value="query.text"
        @input="query = { ...query, text: ($event.target as HTMLInputElement).value }"
        @keydown.enter.prevent="rows()[0]?.click()"
      />
      <SearchOptions v-model="query" />
    </label>

    <p v-if="problem" class="note problem" role="alert">{{ problem }}</p>
    <p v-else class="note" role="status">
      {{ isSlow ? "Searching…" : found && count === 0 ? "No file has this text." : summary }}
    </p>

    <div v-if="!problem" ref="list" class="list">
      <section v-for="{ path, matches } in found?.files" :key="path" :aria-label="path">
        <h3 class="file" :title="path">
          <FileIcon :name="baseName(path)" />
          <span class="name">{{ baseName(path) }}</span>
          <span class="folder">{{ parentFolder(path) }}</span>
          <span class="count">{{ matches.length }}</span>
        </h3>
        <button
          v-for="match in matches"
          :key="`${match.line}:${match.column}`"
          type="button"
          class="match"
          :title="`Line ${match.line}`"
          @click="emit('open', path, match)"
        >
          {{ match.before }}<mark class="found">{{ match.found }}</mark
          >{{ match.after }}
        </button>
      </section>
    </div>
  </section>
</template>

<style scoped>
.search {
  --control-size: 28px;
  --hit-target: 28px;
  display: flex;
  flex-direction: column;
  height: 100%;
  padding-inline: var(--space-2);
  font-size: var(--text-small);
}

.header,
.box,
.file {
  display: flex;
  flex: none;
  align-items: center;
}

.header {
  gap: var(--space-1);
  height: var(--header-height);
}

.title,
.file,
.note {
  margin: 0;
  font-size: inherit;
}

.title {
  font-weight: 600;
}

.box {
  gap: var(--space-2);
  height: 32px;
  padding: 0 5px 0 var(--space-2);
  border-radius: var(--radius-medium);
  background: var(--bg-hover);
}

.icon {
  flex: none;
  color: var(--text-secondary);
}

.field {
  flex: 1;
  min-width: 0;
  padding: 0;
  border: 0;
  outline: none;
  background: none;
  color: var(--text-primary);
  font: inherit;
}

.field::placeholder,
.note,
.folder,
.count {
  color: var(--text-tertiary);
}

.note {
  flex: none;
  min-height: 28px;
  padding: var(--space-1) var(--space-2);
  font-size: 12px;
  line-height: 20px;
}

.problem {
  color: var(--text-danger);
}

.list {
  flex: 1;
  min-height: 0;
  padding-bottom: var(--space-4);
  overflow-y: auto;
}

/* A repository can have hundreds of files with a common word. */
.list > section {
  padding-bottom: var(--space-2);
  content-visibility: auto;
  contain-intrinsic-height: auto 90px;
}

.file {
  gap: 6px;
  height: var(--control-size);
  padding-inline: var(--space-2);
  color: var(--text-primary);
  font-weight: 500;
}

.name,
.folder,
.match {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.folder {
  flex: 1;
  min-width: 0;
  font-size: 12px;
  font-weight: 400;
}

.count {
  font-size: 12px;
  font-weight: 400;
  font-variant-numeric: tabular-nums;
}

.match {
  display: block;
  width: 100%;
  height: 24px;
  padding: 0 var(--space-2) 0 calc(var(--space-6) + 6px);
  border: 0;
  border-radius: var(--radius-small);
  outline: none;
  background: none;
  color: var(--text-secondary);
  font: 12px/24px var(--font-mono);
  text-align: left;
  white-space: pre;
}

.match:hover {
  background: var(--bg-hover);
}

.match:focus {
  background: var(--bg-selected);
}

.found {
  border-radius: 3px;
  background: var(--bg-match);
  color: var(--text-primary);
}
</style>
