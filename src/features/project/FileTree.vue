<script setup lang="ts">
import { storeToRefs } from "pinia";
import { computed, nextTick, reactive, shallowRef, useTemplateRef, watch } from "vue";
import {
  Add,
  ChevronRight,
  Copy,
  DocumentCopy,
  Edit,
  FilePlus,
  FolderAdd,
  FolderOpen,
  Link2,
  Magnifier,
  Minimize,
  Pen,
  SearchNormal,
  SidebarRight,
  Trash2,
} from "reicon-vue";
import { isMac, shortcutLabel } from "../../lib/platform";
import Button from "../../ui/Button.vue";
import ConfirmDialog from "../../ui/ConfirmDialog.vue";
import ContextMenu, { type MenuItem } from "../../ui/ContextMenu.vue";
import FileIcon from "../../ui/file-icons/FileIcon.vue";
import IconButton from "../../ui/IconButton.vue";
import { filesOf, projectApi, type Entry } from "./api";
import { baseName, parentFolder, searchFiles, useProjectStore } from "./project-store";

const { activePath } = defineProps<{ activePath: string | null }>();
const emit = defineEmits<{
  open: [path: string];
  /** Beside what the center shows. */
  openAside: [path: string];
  renamed: [from: string, to: string];
  removed: [path: string];
  search: [];
}>();

const MOST_FOUND = 100;

const projects = useProjectStore();
const { project, folder: place, error, revision } = storeToRefs(projects);
const { choose, listFiles } = projects;

function files() {
  if (!place.value) throw new Error("No project is open.");
  return filesOf(place.value);
}

const folders = reactive(new Map<string, Entry[]>());
const expanded = reactive(new Set<string>());
const problem = shallowRef<string | null>(null);
const focusedPath = shallowRef<string | null>(null);
const pendingRemoval = shallowRef<Entry | null>(null);
/** The name field: for a new entry in `folder`, or for the entry `from`. */
const naming = shallowRef<{ folder: string; from?: string; isFolder: boolean } | null>(null);
/** The open menu. Without an entry it is about the project folder. */
const menu = shallowRef<{ x: number; y: number; entry: Entry | null } | null>(null);
const name = shallowRef("");
const query = shallowRef("");
const found = shallowRef<string[]>([]);

const root = useTemplateRef<HTMLElement>("root");
const search = useTemplateRef<HTMLInputElement>("search");

interface Row {
  entry: Entry | null; // `null` is the field for a new name.
  depth: number;
}

const rows = computed(() => {
  const list: Row[] = [];
  function add(folder: string, depth: number) {
    const target = naming.value;
    if (target && !target.from && target.folder === folder) list.push({ entry: null, depth });
    for (const entry of folders.get(folder) ?? []) {
      list.push({ entry, depth });
      if (entry.isFolder && expanded.has(entry.path)) add(entry.path, depth + 1);
    }
  }
  add("", 0);
  return list;
});
/** The one row that Tab reaches. */
const tabStop = computed(() => {
  const paths = rows.value.flatMap(({ entry }) => (entry ? [entry.path] : []));
  return [focusedPath.value, activePath].find((path) => path && paths.includes(path)) ?? paths[0];
});

async function loadFolder(folder: string) {
  folders.set(folder, await files().entries(folder));
}

async function refresh() {
  if (!project.value) return;
  try {
    await loadFolder("");
  } catch (reason) {
    problem.value = String(reason);
    return;
  }
  await Promise.all(
    [...expanded].map((folder) =>
      // A folder that is gone needs no message. Its row leaves as well.
      loadFolder(folder).catch(() => {
        expanded.delete(folder);
        folders.delete(folder);
      }),
    ),
  );
}

async function attempt(action: () => Promise<void>): Promise<boolean> {
  problem.value = null;
  try {
    await action();
    return true;
  } catch (reason) {
    problem.value = String(reason);
    return false;
  }
}

function press(entry: Entry) {
  focusedPath.value = entry.path;
  if (!entry.isFolder) emit("open", entry.path);
  else if (expanded.has(entry.path)) expanded.delete(entry.path);
  else void expand(entry.path);
}

function expand(folder: string) {
  return attempt(async () => {
    await loadFolder(folder);
    expanded.add(folder);
  });
}

// Names

async function startNaming(target: NonNullable<typeof naming.value>) {
  query.value = "";
  if (target.folder && !expanded.has(target.folder)) await expand(target.folder);
  naming.value = target;
  name.value = target.from ? baseName(target.from) : "";
  await nextTick();
  const field = root.value?.querySelector<HTMLInputElement>(".name-field");
  field?.focus();
  // Selects the name without its ending, which usually stays.
  const end = target.isFolder ? -1 : name.value.lastIndexOf(".");
  field?.setSelectionRange(0, end > 0 ? end : name.value.length);
}

function startNew(isFolder: boolean) {
  const path = focusedPath.value ?? activePath ?? "";
  const isOpenFolder = expanded.has(path);
  void startNaming({ folder: isOpenFolder ? path : parentFolder(path), isFolder });
}

async function finishNaming(save: boolean) {
  const target = naming.value;
  if (!target) return; // Already done. Removing the field also blurs it.
  naming.value = null;
  const wanted = name.value.trim();
  if (!save || !wanted || wanted === (target.from && baseName(target.from))) return;
  const path = target.folder ? `${target.folder}/${wanted}` : wanted;
  const { from, isFolder } = target;
  const done = await attempt(() => (from ? files().rename(from, path) : files().create(path, isFolder)));
  await refresh();
  if (!done) return;
  focusedPath.value = path;
  if (from) emit("renamed", from, path);
  else if (!isFolder) emit("open", path);
}

async function confirmRemoval() {
  const entry = pendingRemoval.value;
  pendingRemoval.value = null;
  if (!entry) return;
  if (await attempt(() => files().trash(entry.path))) emit("removed", entry.path);
  await refresh();
}

// Menu

const menuItems = computed<MenuItem[]>(() => {
  const entry = menu.value?.entry ?? null;
  const path = entry?.path ?? "";
  const folder = !entry || entry.isFolder ? path : parentFolder(path);
  const fullPath = [place.value, path].filter(Boolean).join("/");
  const create: MenuItem[] = [
    { label: "New file", icon: FilePlus, run: () => void startNaming({ folder, isFolder: false }) },
    { label: "New folder", icon: FolderAdd, run: () => void startNaming({ folder, isFolder: true }) },
  ];
  const reveal: MenuItem = {
    label: isMac ? "Show in Finder" : "Show in the file manager",
    icon: FolderOpen,
    run: () => void attempt(() => projectApi.reveal(fullPath)),
  };
  const copyPath: MenuItem = { label: "Copy path", icon: Copy, run: () => copy(fullPath) };
  if (!entry) {
    return [...create, copyPath, reveal, { label: "Close all folders", icon: Minimize, run: () => expanded.clear() }];
  }
  const change: MenuItem[] = [{ label: "Rename", icon: Pen, shortcut: "F2", run: () => rename(entry) }];
  if (!entry.isFolder) change.push({ label: "Duplicate", icon: DocumentCopy, run: () => void duplicate(entry) });
  const beside: MenuItem = { label: "Open in the sidebar", icon: SidebarRight, run: () => emit("openAside", path) };
  return [
    ...(entry.isFolder ? [] : [beside]),
    ...create,
    ...change,
    copyPath,
    { label: "Copy path in project", icon: Link2, run: () => copy(path) },
    reveal,
    {
      label: "Move to Trash",
      icon: Trash2,
      isDanger: true,
      shortcut: isMac ? "⌘⌫" : "Delete",
      run: () => (pendingRemoval.value = entry),
    },
  ];
});

function openMenu(event: MouseEvent, entry: Entry | null) {
  if (entry) focusedPath.value = entry.path;
  menu.value = { x: event.clientX, y: event.clientY, entry };
}

function closeMenu(cancelled: boolean) {
  const path = menu.value?.entry?.path;
  menu.value = null;
  if (cancelled) focusRow(path);
}

function copy(text: string) {
  void attempt(() => navigator.clipboard.writeText(text));
}

async function duplicate(entry: Entry) {
  await attempt(async () => {
    const path = await files().duplicate(entry.path);
    await refresh();
    emit("open", path);
  });
}

// Keyboard

function focusRow(path: string | undefined) {
  if (path === undefined) return;
  focusedPath.value = path;
  void nextTick(() => root.value?.querySelector<HTMLElement>(`[data-path="${CSS.escape(path)}"]`)?.focus());
}

function handleKey(event: KeyboardEvent, entry: Entry) {
  const entries = rows.value.flatMap((row) => (row.entry ? [row.entry] : []));
  const index = entries.findIndex(({ path }) => path === entry.path);
  const isExpanded = expanded.has(entry.path);
  if (event.key === "ArrowDown") focusRow(entries[index + 1]?.path);
  else if (event.key === "ArrowUp") focusRow(entries[index - 1]?.path);
  else if (event.key === "ArrowRight" && entry.isFolder) {
    if (isExpanded) focusRow(entries[index + 1]?.path);
    else void expand(entry.path);
  } else if (event.key === "ArrowLeft") {
    if (isExpanded) expanded.delete(entry.path);
    else focusRow(parentFolder(entry.path) || undefined);
  } else if (event.key === "F2") rename(entry);
  else if (event.key === "Delete" || (event.key === "Backspace" && event.metaKey)) {
    pendingRemoval.value = entry;
  } else if (event.key === "ContextMenu" || (event.key === "F10" && event.shiftKey)) {
    const { left, bottom } = (event.currentTarget as HTMLElement).getBoundingClientRect();
    menu.value = { x: left + 24, y: bottom, entry };
  } else return;
  event.preventDefault();
}

function rename(entry: Entry) {
  void startNaming({ folder: parentFolder(entry.path), from: entry.path, isFolder: entry.isFolder });
}

function openFirstFound() {
  if (found.value[0]) openFound(found.value[0]);
}

function openFound(path: string) {
  query.value = "";
  emit("open", path);
}

watch(
  place,
  () => {
    folders.clear();
    expanded.clear();
    focusedPath.value = null;
    query.value = "";
    void refresh();
  },
  { immediate: true },
);
watch(revision, refresh);

/** The list of all files takes a moment in a large project. */
const hasSearched = shallowRef(false);
watch([query, revision], async ([wanted]) => {
  if (!wanted.trim()) {
    [found.value, hasSearched.value] = [[], false];
    return;
  }
  await attempt(async () => {
    const paths = await listFiles();
    if (wanted === query.value) [found.value, hasSearched.value] = [searchFiles(paths, wanted, MOST_FOUND), true];
  });
});

// Shows where the open file is.
watch(
  () => activePath,
  async (path) => {
    if (!path || !project.value) return;
    const parts = path.split("/").slice(0, -1);
    for (let i = 1; i <= parts.length; i++) {
      const folder = parts.slice(0, i).join("/");
      if (!expanded.has(folder) && !(await expand(folder))) return;
    }
    focusedPath.value = path;
    await nextTick();
    root.value?.querySelector(`[data-path="${CSS.escape(path)}"]`)?.scrollIntoView({ block: "nearest" });
  },
);

defineExpose({
  focusSearch: () => {
    search.value?.focus();
    search.value?.select();
  },
});
</script>

<template>
  <section ref="root" class="files" aria-label="Files" @contextmenu.prevent="project && openMenu($event, null)">
    <div v-if="!project" class="no-project">
      <Button @click="choose">Open a folder</Button>
    </div>
    <template v-else>
      <!-- The top row of the sidebar, so it also moves the window. -->
      <header class="header" data-tauri-drag-region>
        <h2 class="title" data-tauri-drag-region :title="place ?? undefined">{{ project.name }}</h2>
        <IconButton
          small
          :icon="SearchNormal"
          label="Search in the project"
          :shortcut="shortcutLabel('F', { shift: true })"
          @click="emit('search')"
        />
        <IconButton small :icon="Add" label="New file" @click="startNew(false)" />
        <IconButton small :icon="FolderAdd" label="New folder" @click="startNew(true)" />
      </header>

      <!-- Text fields keep their own menu. -->
      <label class="search" @contextmenu.stop>
        <Magnifier :size="14" aria-hidden="true" />
        <input
          ref="search"
          v-model="query"
          class="field"
          type="text"
          placeholder="Search files"
          aria-label="Search files"
          autocomplete="off"
          spellcheck="false"
          @keydown.enter="openFirstFound"
          @keydown.esc="query = ''"
        />
      </label>
    </template>

    <p v-if="problem ?? error" class="note problem" role="alert">{{ problem ?? error }}</p>

    <ul v-if="query.trim()" class="list" aria-label="Files that match">
      <li v-for="path in found" :key="path">
        <button
          type="button"
          class="row"
          :title="path"
          @click="openFound(path)"
          @contextmenu.prevent.stop="openMenu($event, { name: baseName(path), path, isFolder: false })"
        >
          <FileIcon :name="baseName(path)" />
          <span class="name">{{ baseName(path) }}</span>
          <span class="folder">{{ parentFolder(path) }}</span>
        </button>
      </li>
      <li v-if="found.length === 0" class="note">
        {{ hasSearched ? "No file matches your search." : "Searching…" }}
      </li>
    </ul>
    <div v-else-if="project" class="list" role="tree" :aria-label="`Files in ${project.name}`">
      <template v-for="{ entry, depth } in rows" :key="entry?.path ?? ' new'">
        <input
          v-if="!entry || naming?.from === entry.path"
          v-model="name"
          class="name-field"
          type="text"
          @contextmenu.stop
          :style="{ '--depth': depth }"
          :aria-label="naming?.isFolder ? 'Folder name' : 'File name'"
          :placeholder="naming?.isFolder ? 'Folder name' : 'File name'"
          autocomplete="off"
          spellcheck="false"
          @keydown.enter="finishNaming(true)"
          @keydown.esc.stop="finishNaming(false)"
          @blur="finishNaming(true)"
        />
        <div
          v-else
          class="row"
          :class="{ active: entry.path === activePath, 'has-menu': menu?.entry?.path === entry.path }"
          role="treeitem"
          :data-path="entry.path"
          :style="{ '--depth': depth }"
          :aria-level="depth + 1"
          :aria-expanded="entry.isFolder ? expanded.has(entry.path) : undefined"
          :aria-selected="entry.path === activePath"
          :tabindex="entry.path === tabStop ? 0 : -1"
          @click="press(entry)"
          @contextmenu.prevent.stop="openMenu($event, entry)"
          @focus="focusedPath = entry.path"
          @keydown.self.enter.prevent="press(entry)"
          @keydown.self.space.prevent="press(entry)"
          @keydown.self="handleKey($event, entry)"
        >
          <ChevronRight v-if="entry.isFolder" class="chevron" :size="12" aria-hidden="true" />
          <span v-else class="chevron" />
          <FileIcon
            :name="entry.name"
            :folder="entry.isFolder ? (expanded.has(entry.path) ? 'open' : 'closed') : undefined"
          />
          <span class="name">{{ entry.name }}</span>
          <span class="actions" @click.stop>
            <IconButton small :icon="Edit" :label="`Rename ${entry.name}`" tabindex="-1" @click="rename(entry)" />
            <IconButton
              small
              :icon="Trash2"
              :label="`Move ${entry.name} to the Trash`"
              tabindex="-1"
              @click="pendingRemoval = entry"
            />
          </span>
        </div>
      </template>
      <p v-if="rows.length === 0 && folders.has('')" class="note">This folder is empty.</p>
    </div>

    <ContextMenu
      v-if="menu"
      :key="`${menu.x},${menu.y}`"
      :x="menu.x"
      :y="menu.y"
      :items="menuItems"
      :label="menu.entry ? `Actions for ${menu.entry.name}` : 'Actions for the project'"
      @close="closeMenu"
    />
    <ConfirmDialog
      v-if="pendingRemoval"
      :title="pendingRemoval.isFolder ? 'Move this folder to the Trash?' : 'Move this file to the Trash?'"
      is-danger
      confirm-label="Move to Trash"
      @confirm="confirmRemoval"
      @cancel="pendingRemoval = null"
    >
      <strong>{{ pendingRemoval.name }}</strong>
      {{ pendingRemoval.isFolder ? "goes with everything in it." : "can be put back from there." }}
    </ConfirmDialog>
  </section>
</template>

<style scoped>
.files {
  --control-size: 28px;
  --hit-target: 28px;
  display: flex;
  flex-direction: column;
  height: 100%;
  padding-inline: var(--space-2);
  font-size: var(--text-small);
}

.no-project {
  display: grid;
  flex: 1;
  place-content: center;
}

.header,
.search,
.row,
.name-field {
  display: flex;
  flex: none;
  align-items: center;
  width: 100%;
  height: var(--control-size);
  border-radius: var(--radius-small);
}

.header {
  height: var(--header-height);
  padding-left: var(--space-2);
}

.title {
  flex: 1;
  margin: 0;
  overflow: hidden;
  font-size: inherit;
  font-weight: 600;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.search {
  gap: var(--space-2);
  padding-inline: var(--space-2);
  color: var(--text-secondary);
}

.search:focus-within {
  background: var(--bg-hover);
}

.field,
.name-field {
  min-width: 0;
  border: 0;
  outline: none;
  background: none;
  color: var(--text-primary);
  font: inherit;
}

.field {
  flex: 1;
  padding: 0;
}

.field::placeholder,
.name-field::placeholder {
  color: var(--text-secondary);
}

.name-field {
  padding: 0 var(--space-2) 0 calc(var(--space-6) + var(--depth) * var(--space-3));
  box-shadow: inset 0 0 0 1px var(--border-strong);
}

.list {
  flex: 1;
  min-height: 0;
  margin: 0;
  padding: 0 0 var(--space-2);
  overflow-y: auto;
  list-style: none;
}

.row {
  gap: 6px;
  padding: 0 0 0 calc(var(--space-2) + var(--depth, 0) * var(--space-3));
  border: 0;
  background: none;
  color: var(--text-secondary);
  font: inherit;
  text-align: left;
  cursor: default;
}

.row:hover,
.row.has-menu {
  background: var(--bg-hover);
}

.row.active {
  background: var(--bg-selected);
  color: var(--text-primary);
}

.row:focus-visible {
  outline: none;
  background: var(--bg-selected);
}

.chevron {
  flex: none;
  width: 12px;
  opacity: 0.7;
  transition: transform var(--duration-fast) var(--ease-out);
}

.row[aria-expanded="true"] > .chevron {
  transform: rotate(90deg);
}

.name {
  flex: 1;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

button.row > .name {
  flex: none;
  max-width: 70%;
  color: var(--text-primary);
}

.folder {
  flex: 1;
  overflow: hidden;
  font-size: 12px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.actions {
  display: none;
}

.row:hover > .actions {
  display: flex;
}

.note {
  margin: 0;
  padding: var(--space-1) var(--space-2);
  color: var(--text-secondary);
}

.problem {
  color: var(--text-danger);
}
</style>
