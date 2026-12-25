<script setup lang="ts">
import { computed, nextTick, onMounted, shallowRef, useId, useTemplateRef, watch } from "vue";
import { Add, FolderConnection, Hierarchy, Magnifier, X } from "reicon-vue";
import { useSettingsStore, type Place } from "../../lib/settings";
import ChoiceGroup from "../../ui/ChoiceGroup.vue";
import ConfirmDialog from "../../ui/ConfirmDialog.vue";
import { gitOf, type KeptWorktree } from "../project/git-api";
import { baseName } from "../project/project-store";
import { useTerminalsStore } from "../terminal/terminals-store";
import { useChatsStore } from "./chats-store";
import { useWorktreesStore } from "./worktrees-store";

/** What a new worktree of a project gets, and those that no chat uses any more. */
const { project } = defineProps<{ project: string }>();
const emit = defineEmits<{ close: [] }>();

const chats = useChatsStore();
const terminals = useTerminalsStore();
const { restore } = useWorktreesStore();
const git = gitOf(project);
const id = useId();
const field = useTemplateRef<HTMLInputElement>("field");
const problem = shallowRef("");

const textOf = (reason: unknown) => String(reason).replace(/^Git: ((error|fatal): )?/, "");
async function attempt(work: () => Promise<void>): Promise<boolean> {
  problem.value = "";
  try {
    await work();
    return true;
  } catch (reason) {
    problem.value = textOf(reason);
    return false;
  }
}

// Where new chats work

const settings = useSettingsStore();
const places = computed(() => [
  {
    value: "usual" as const,
    label: `As in the settings (${settings.chatPlace === "project" ? "project folder" : "new worktree"})`,
  },
  { value: "project" as const, label: "Project folder" },
  { value: "worktree" as const, label: "New worktree" },
]);
const place = computed<Place | "usual">({
  get: () => settings.projectPlaces[project] ?? "usual",
  set: (chosen) => {
    const { [project]: _, ...others } = settings.projectPlaces;
    settings.projectPlaces = chosen === "usual" ? others : { ...others, [project]: chosen };
  },
});

// What a new one gets

const files = shallowRef<string[]>([]);
const suggestions = shallowRef<string[]>([]);
const command = shallowRef("");
const newFile = shallowRef("");
const offered = computed(() => suggestions.value.filter((file) => !files.value.includes(file)));

async function change(next: { files?: string[]; command?: string }): Promise<boolean> {
  const setup = { files: files.value, command: command.value, ...next };
  return attempt(async () => {
    await git.changeWorktreeSetup(setup);
    files.value = setup.files;
  });
}

async function addFile(path: string) {
  const file = path.trim();
  if (!file || files.value.includes(file)) return;
  if (await change({ files: [...files.value, file] })) newFile.value = "";
}

// Those that are left over

type Row = { key: string; name: string; about: string; worktree?: KeptWorktree };
const worktrees = shallowRef<KeptWorktree[]>([]);
const merged = shallowRef<string[]>([]);
const isReady = shallowRef(false);
const query = shallowRef("");
const activeIndex = shallowRef(0);
const list = useTemplateRef<HTMLElement>("list");

const rows = computed<Row[]>(() => {
  const left = worktrees.value
    .filter(({ path }) => chats.chatsIn(path).length === 0)
    .map((worktree) => ({
      key: worktree.path,
      name: worktree.branch ?? baseName(worktree.path),
      about: worktree.isMissing
        ? "The folder is gone"
        : worktree.changes > 0
          ? `${worktree.changes} not committed`
          : "No changes",
      worktree,
    }));
  const branches = merged.value.map((name) => ({ key: name, name, about: "Merged branch" }));
  return [...left, ...branches];
});
const shown = computed(() =>
  rows.value.filter(({ name }) => name.toLowerCase().includes(query.value.trim().toLowerCase())),
);
const active = computed<Row | undefined>(() => shown.value[activeIndex.value]);
watch(shown, ({ length }) => (activeIndex.value = Math.max(0, Math.min(activeIndex.value, length - 1))));
watch(activeIndex, () => list.value?.querySelector("[aria-selected=true]")?.scrollIntoView({ block: "nearest" }), {
  flush: "post",
});

const look = () =>
  attempt(async () => {
    const found = await git.worktrees();
    worktrees.value = found.worktrees;
    merged.value = found.merged;
    isReady.value = true;
  });

/** The one that is made again or removed now. */
const busy = shallowRef<{ key: string; text: string } | null>(null);

/** Goes on there in a new chat. */
async function open({ key, worktree }: Row) {
  if (!worktree || busy.value) return;
  if (worktree.isMissing) {
    busy.value = { key, text: "Making it again…" };
    const isBack = await attempt(() => restore(project, worktree.path));
    busy.value = null;
    if (!isBack) return;
  }
  chats.createIn(project, worktree.path);
  emit("close");
}

/** One with changes that would be lost. */
const removing = shallowRef<Row | null>(null);
async function remove(row: Row, force = false) {
  removing.value = null;
  if (busy.value) return;
  const { worktree } = row;
  if (worktree && worktree.changes > 0 && !force) return void (removing.value = row);
  busy.value = { key: row.key, text: worktree ? "Removing…" : "Deleting…" };
  await attempt(async () => {
    if (!worktree) return git.deleteBranch(row.name);
    await terminals.closeAll(worktree.path);
    await git.removeWorktree(worktree.path, force);
  });
  const failure = problem.value;
  await look();
  busy.value = null;
  problem.value ||= failure;
  await nextTick();
  list.value?.focus();
}

function handleKey(event: KeyboardEvent) {
  if (event.isComposing) return;
  const { length } = shown.value;
  const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
  const isInSearch = event.target instanceof HTMLInputElement;
  if (step !== 0 && length > 0) activeIndex.value = (activeIndex.value + step + length) % length;
  else if (event.key === "Enter" && active.value) void open(active.value);
  else if ((event.key === "Delete" || event.key === "Backspace") && !isInSearch && active.value)
    void remove(active.value);
  else return;
  event.preventDefault();
}

void look();
void attempt(async () => {
  const setup = await git.worktreeSetup();
  files.value = setup.files;
  command.value = setup.command;
  suggestions.value = setup.suggestions;
});
onMounted(() => field.value?.focus({ preventScroll: true }));
</script>

<template>
  <section class="page" aria-label="Worktrees" @keydown.esc="!removing && emit('close')">
    <div class="scroller">
      <h1 class="heading">Worktrees of {{ baseName(project) }}</h1>
      <p class="about">
        Each one is a folder of its own for a chat. Git only brings what is committed, so say here what else a new one
        needs.
      </p>
      <p v-if="problem" class="note problem" role="alert">{{ problem }}</p>

      <h2 class="group">New chats work in</h2>
      <div class="places"><ChoiceGroup v-model="place" :options="places" label="New chats work in" /></div>

      <h2 class="group">Files to copy</h2>
      <ul class="files">
        <li v-for="file in files" :key="file" class="file">
          <span class="title">{{ file }}</span>
          <button
            type="button"
            class="remove"
            :aria-label="`Do not copy ${file}`"
            @click="change({ files: files.filter((other) => other !== file) })"
          >
            <X :size="14" aria-hidden="true" />
          </button>
        </li>
      </ul>
      <input
        ref="field"
        v-model="newFile"
        class="input"
        type="text"
        placeholder="Add a file that Git ignores, such as .env"
        aria-label="Add a file to copy"
        autocomplete="off"
        autocapitalize="off"
        spellcheck="false"
        @keydown.enter.prevent="addFile(newFile)"
      />
      <div v-if="offered.length > 0" class="offered">
        <button v-for="file in offered" :key="file" type="button" class="offer" @click="addFile(file)">
          <Add :size="14" aria-hidden="true" />{{ file }}
        </button>
      </div>

      <h2 class="group">Command to run</h2>
      <input
        v-model="command"
        class="input code"
        type="text"
        placeholder="pnpm install"
        aria-label="Command to run in a new worktree"
        autocomplete="off"
        autocapitalize="off"
        spellcheck="false"
        @change="change({ command: command.trim() })"
      />
      <p class="note">
        Runs in a terminal of the new worktree. <code>$KRAKEN_PROJECT_ROOT</code> and
        <code>$KRAKEN_WORKTREE_PATH</code> name the two folders.
      </p>

      <h2 class="group">Not used by a chat</h2>
      <label v-if="rows.length > 1" class="find">
        <Magnifier :size="14" aria-hidden="true" />
        <input
          v-model="query"
          class="field"
          type="text"
          role="combobox"
          placeholder="Search"
          aria-label="Search worktrees and branches"
          aria-expanded="true"
          :aria-controls="id"
          :aria-activedescendant="active ? `${id}-${activeIndex}` : undefined"
          autocomplete="off"
          spellcheck="false"
          @keydown="handleKey"
        />
      </label>
      <div
        v-if="shown.length > 0"
        :id="id"
        ref="list"
        class="rows"
        role="listbox"
        tabindex="0"
        aria-label="Worktrees and branches that no chat uses"
        :aria-activedescendant="`${id}-${activeIndex}`"
        @keydown="handleKey"
      >
        <div
          v-for="(row, i) in shown"
          :id="`${id}-${i}`"
          :key="row.key"
          class="entry"
          :class="{ active: i === activeIndex }"
          role="option"
          :aria-selected="i === activeIndex"
          :title="row.key"
          @mousemove="activeIndex = i"
          @click="open(row)"
        >
          <component :is="row.worktree ? FolderConnection : Hierarchy" class="icon" :size="16" aria-hidden="true" />
          <span class="title">{{ row.name }}</span>
          <span class="age" role="status">{{ busy?.key === row.key ? busy.text : row.about }}</span>
          <button type="button" class="action" tabindex="-1" :disabled="busy !== null" @click.stop="remove(row)">
            {{ row.worktree ? "Remove" : "Delete" }}
          </button>
        </div>
      </div>
      <p v-else-if="isReady" class="note">
        {{ query ? "Nothing matches your search." : "Nothing is left over. Every worktree belongs to a chat." }}
      </p>
    </div>

    <footer class="footer">
      <span class="hint">Kept on your computer only.</span>
      <span v-if="shown.length > 0" class="keys" aria-hidden="true">
        <span><kbd>↑</kbd><kbd>↓</kbd> Choose</span>
        <span v-if="active?.worktree"><kbd>↵</kbd> New chat in it</span>
        <span><kbd>⌫</kbd> Remove</span>
      </span>
      <button type="button" class="back" @click="emit('close')"><kbd>esc</kbd> Back</button>
    </footer>

    <ConfirmDialog
      v-if="removing"
      title="Remove this worktree?"
      confirm-label="Remove it with its changes"
      is-danger
      @confirm="remove(removing, true)"
      @cancel="removing = null"
    >
      <strong>{{ removing.name }}</strong> has
      {{ removing.worktree?.changes === 1 ? "1 file" : `${removing.worktree?.changes} files` }} that you did not commit.
      They are lost. The branch stays.
    </ConfirmDialog>
  </section>
</template>

<style scoped src="../../ui/list-page.css"></style>
<style scoped>
.scroller {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  overscroll-behavior: contain;
}

.heading {
  margin: 0;
  padding: var(--space-2) var(--space-3) 0;
  font-size: var(--text-heading);
  font-weight: 600;
}

.about {
  margin: 0;
  padding: var(--space-1) var(--space-3) 0;
  color: var(--text-secondary);
  line-height: 1.5;
}

/* Only these, because the root of `ChoiceGroup` has the same name. */
h2.group {
  margin: 0;
  padding: var(--space-6) var(--space-3) var(--space-1);
  color: var(--text-tertiary);
  font-size: 12px;
  font-weight: 500;
}

.places {
  display: flex;
  padding: var(--space-1) var(--space-3) 0;
}

.files {
  margin: 0;
  padding: 0;
  list-style: none;
}

.file {
  display: flex;
  align-items: center;
  height: 32px;
  padding-left: var(--space-3);
  border-radius: var(--radius-medium);
  color: var(--text-primary);
}

.file:hover {
  background: var(--bg-hover);
}

.remove {
  display: grid;
  place-items: center;
  width: 32px;
  height: 32px;
  padding: 0;
  border: 0;
  background: none;
  color: var(--text-tertiary);
}

.remove:hover {
  color: var(--text-primary);
}

.input {
  width: calc(100% - 2 * var(--space-3));
  height: 34px;
  margin: var(--space-1) var(--space-3) 0;
  padding-inline: var(--space-3);
  border: 0;
  border-radius: var(--radius-medium);
  outline: none;
  background: var(--bg-hover);
  color: var(--text-primary);
  font: inherit;
  transition: background-color var(--duration-fast) var(--ease-out);
}

.input:focus {
  background: var(--bg-selected);
}

.input::placeholder {
  color: var(--text-tertiary);
}

.code,
code {
  font-family: var(--font-mono);
  font-size: 12px;
}

.offered {
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-1);
  padding: var(--space-1) var(--space-1) 0;
}

.offer,
.action {
  display: flex;
  align-items: center;
  gap: 6px;
  height: 28px;
  padding-inline: var(--space-2);
  border: 0;
  border-radius: var(--radius-medium);
  background: none;
  color: var(--text-secondary);
  font: inherit;
  font-size: 12px;
}

.offer:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.find {
  display: flex;
  align-items: center;
  gap: var(--space-3);
  height: 32px;
  padding-inline: var(--space-3);
  color: var(--text-tertiary);
}

.find .field {
  font-size: inherit;
}

/* The active row shows where the keyboard is. */
.rows {
  outline: none;
}

.rows:not(:focus, :hover) .entry.active {
  background: none;
  color: var(--text-secondary);
}

.find:focus-within + .rows .entry.active {
  background: var(--bg-selected);
  color: var(--text-primary);
}

.icon {
  flex: none;
}

.action {
  display: none;
  margin-right: calc(-1 * var(--space-2));
}

.action:hover {
  background: var(--bg-hover);
  color: var(--text-danger);
}

.entry.active .action {
  display: flex;
}

.rows:not(:focus, :hover) .entry.active .action {
  display: none;
}

.footer {
  padding-top: var(--space-3);
}
</style>
