<script setup lang="ts">
import { storeToRefs } from "pinia";
import { computed, shallowRef } from "vue";
import { Magnifier, MessageText, TriangleWarning, Undo } from "reicon-vue";
import Button from "../../ui/Button.vue";
import CheckBox from "../../ui/CheckBox.vue";
import ConfirmDialog from "../../ui/ConfirmDialog.vue";
import FileIcon from "../../ui/file-icons/FileIcon.vue";
import CommitBox from "../git/CommitBox.vue";
import { publishOf } from "../git/publish-api";
import { usePublishStore } from "../git/publish-store";
import { useSyncStore } from "../git/sync-store";
import type { Change } from "../project/git-api";
import { baseName, parentFolder, useProjectStore } from "../project/project-store";
import { useChangesStore } from "./changes-store";
import LineCount from "./LineCount.vue";
import ScopePicker from "./ScopePicker.vue";

/** The right sidebar of the changes: the files of the next commit, and its message. */
const { agent } = defineProps<{ agent?: string }>();
const emit = defineEmits<{ ask: [text: string]; open: [] }>();

const changes = useChangesStore();
const publish = usePublishStore();
const { work } = storeToRefs(publish);
const { scope, files, isReady, error, active, chosen, comments, picked, pickedPaths, parts } = storeToRefs(changes);
const { sync } = storeToRefs(useSyncStore());
/** Nothing to choose: another comparison, or a merge that is only finished as a whole. */
const isFixed = computed(() => scope.value !== null || Boolean(sync.value?.unfinished));
const conflicts = computed(
  () => new Map(scope.value ? [] : sync.value?.conflicts.map(({ path, hasMarks }) => [path, hasMarks])),
);
const query = shallowRef("");
/** Those with a conflict first, because nothing goes on without them. */
const shown = computed(() =>
  (files.value ?? [])
    .filter(({ path, from }) => `${from ?? ""}\n${path}`.toLowerCase().includes(query.value.trim().toLowerCase()))
    .sort((a, b) => Number(conflicts.value.has(b.path)) - Number(conflicts.value.has(a.path))),
);
const isCommented = (path: string) => comments.value.some((comment) => comment.path === path);

const EMPTY = {
  last: "Nothing changed since the last commit.",
  base: "The branch adds nothing to it.",
  commit: "This commit changed no file of the project.",
};

const { folder } = storeToRefs(useProjectStore());
const problem = shallowRef("");
async function startGit() {
  if (!folder.value) return;
  problem.value = "";
  try {
    await publishOf(folder.value).init();
    await changes.look();
  } catch (reason) {
    problem.value = String(reason);
  }
}

const discarding = shallowRef<Change | null>(null);
async function discard() {
  const file = discarding.value;
  discarding.value = null;
  if (!file) return;
  // The new name of a file is a new file for Git.
  const isNew = (path: string) => path === file.path && (file.kind === "added" || file.from !== undefined);
  await publish.discard(file.from ? [file.from, file.path] : [file.path], isNew);
}

function handleKey(event: KeyboardEvent, file: Change) {
  if (isFixed.value) return;
  if (event.key === " ") changes.pick(file.path);
  else if (event.key === "Backspace" || event.key === "Delete") {
    if (!work.value.doing) discarding.value = file;
  } else return;
  event.preventDefault();
}
</script>

<template>
  <section class="files" aria-label="Changed files">
    <header class="header" data-tauri-drag-region>
      <CheckBox
        v-if="files?.length && !isFixed"
        class="all"
        :on="picked.length === files.length && parts.length === 0"
        :some="picked.length > 0"
        aria-label="Commit all files"
        title="All files of the next commit"
        @toggle="changes.pick()"
      />
      <ScopePicker class="scope" />
      <span v-if="files?.length" class="count">{{
        isFixed || picked.length === files.length ? files.length : `${picked.length} of ${files.length}`
      }}</span>
    </header>
    <label v-if="files && files.length > 1" class="search">
      <Magnifier :size="14" aria-hidden="true" />
      <input
        v-model="query"
        class="field"
        type="text"
        placeholder="Search"
        aria-label="Search changed files"
        autocomplete="off"
        spellcheck="false"
        @keydown.esc="query = ''"
      />
    </label>
    <ul v-if="shown.length > 0" class="list">
      <li v-for="file in shown" :key="file.path" class="row" :class="{ fixed: isFixed }">
        <CheckBox
          v-if="!isFixed"
          class="pick"
          :on="changes.isPicked(file.path) && !changes.partOf(file.path)"
          :some="changes.isPicked(file.path)"
          tabindex="-1"
          :aria-label="`Commit ${file.path}`"
          @toggle="changes.pick(file.path)"
        />
        <button
          type="button"
          class="file"
          :class="{ active: file === active, removed: file.kind === 'removed' }"
          :aria-current="file === active ? 'true' : undefined"
          :title="file.from ? `${file.from} → ${file.path}` : file.path"
          @click="((chosen = file.path), emit('open'))"
          @keydown="handleKey($event, file)"
        >
          <FileIcon class="icon" :name="baseName(file.path)" />
          <span class="name">{{ baseName(file.path) }}</span>
          <span class="folder">{{ parentFolder(file.path) }}</span>
          <MessageText v-if="isCommented(file.path)" class="commented" :size="14" aria-label="Has a comment" />
          <TriangleWarning
            v-if="conflicts.has(file.path)"
            class="conflict"
            :class="{ open: conflicts.get(file.path) }"
            :size="14"
            :aria-label="conflicts.get(file.path) ? 'Has a conflict' : 'Had a conflict'"
          />
          <LineCount class="lines" :change="file" />
        </button>
        <button
          v-if="!isFixed"
          type="button"
          class="discard"
          tabindex="-1"
          :aria-label="`Discard the changes of ${file.path}`"
          :title="work.doing ? `Wait until this is done: ${work.doing}` : 'Discard the changes (Delete)'"
          :disabled="work.doing !== null"
          @click="discarding = file"
        >
          <Undo :size="14" aria-hidden="true" />
        </button>
      </li>
    </ul>
    <p v-else-if="files?.length" class="empty">Nothing matches your search.</p>
    <template v-else-if="isReady && !error">
      <p class="empty">{{ files ? EMPTY[scope?.type ?? "last"] : "This project is not in Git yet." }}</p>
      <Button v-if="!files" class="start" @click="startGit">Start with Git</Button>
      <p v-if="problem" class="empty problem" role="alert">{{ problem }}</p>
    </template>
    <CommitBox
      v-if="!scope"
      class="bottom"
      :paths="pickedPaths"
      :parts="parts"
      :agent="agent"
      @ask="emit('ask', $event)"
    />
    <ConfirmDialog
      v-if="discarding"
      title="Discard these changes?"
      is-danger
      :confirm-label="discarding.kind === 'added' ? 'Move to the Trash' : 'Discard'"
      @confirm="discard"
      @cancel="discarding = null"
    >
      <strong>{{ baseName(discarding.path) }}</strong>
      {{
        discarding.kind === "added"
          ? "is new, so it moves to the Trash."
          : discarding.from
            ? `gets its old name and place back, ${discarding.from}, as in the last commit.`
            : "goes back to the last commit."
      }}
    </ConfirmDialog>
  </section>
</template>

<style scoped>
.files {
  display: flex;
  flex-direction: column;
  gap: var(--space-1);
  height: 100%;
  padding: 0 var(--space-2) var(--space-2);
}

.header {
  display: flex;
  flex: none;
  align-items: center;
  gap: var(--space-2);
  height: var(--header-height);
  padding-left: var(--space-2);
  font-size: var(--text-small);
}

.header > .count {
  pointer-events: none;
}

.row {
  position: relative;
}

.pick {
  position: absolute;
  top: 6px;
  left: var(--space-2);
  z-index: 1;
}

.row:not(.fixed) .file {
  padding-left: 32px;
}

/* In the place of the line count. */
.discard {
  position: absolute;
  top: 2px;
  right: var(--space-1);
  display: grid;
  place-items: center;
  width: 24px;
  height: 24px;
  padding: 0;
  border: 0;
  border-radius: var(--radius-small);
  background: none;
  color: var(--text-secondary);
  opacity: 0;
}

.discard:hover {
  color: var(--text-primary);
}

.row:hover .discard,
.file:focus-visible + .discard {
  opacity: 1;
}

.row:not(.fixed):hover .lines,
.row:not(.fixed) .file:focus-visible .lines {
  visibility: hidden;
}

.bottom {
  margin-top: auto;
}

.count {
  color: var(--text-tertiary);
}

.search,
.file {
  display: flex;
  flex: none;
  align-items: center;
  gap: var(--space-2);
  width: 100%;
  height: 28px;
  padding-inline: var(--space-2);
  border: 0;
  border-radius: var(--radius-small);
  background: none;
  color: var(--text-secondary);
  font: inherit;
  font-size: var(--text-small);
  text-align: left;
}

.search:focus-within {
  background: var(--bg-hover);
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

.field::placeholder {
  color: var(--text-secondary);
}

.list {
  display: grid;
  flex: 1;
  align-content: start;
  gap: 1px;
  min-height: 0;
  margin: 0;
  padding: 0;
  overflow-y: auto;
  list-style: none;
}

.file {
  transition:
    color var(--duration-fast) var(--ease-out),
    background-color var(--duration-fast) var(--ease-out);
}

.file:hover {
  background: var(--bg-hover);
}

.file.active {
  background: var(--bg-selected);
  color: var(--text-primary);
}

.icon,
.commented {
  flex: none;
}

.commented {
  color: var(--accent-text);
}

.conflict {
  flex: none;
  margin-left: auto;
  color: var(--text-tertiary);
}

.conflict.open {
  color: var(--text-danger);
}

.name,
.folder {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.removed .name {
  text-decoration: line-through;
}

.folder {
  flex: 1 9999;
  min-width: 0;
  color: var(--text-tertiary);
  font-size: 12px;
}

.start {
  align-self: start;
  margin: var(--space-1) var(--space-2);
}

.empty.problem {
  color: var(--text-danger);
  overflow-wrap: anywhere;
}

.empty {
  margin: 0;
  padding: var(--space-1) var(--space-2);
  color: var(--text-secondary);
  font-size: var(--text-small);
}
</style>
