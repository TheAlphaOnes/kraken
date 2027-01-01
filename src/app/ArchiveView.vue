<script setup lang="ts">
import { computed, onMounted, shallowRef, useId, useTemplateRef, watch } from "vue";
import { Archive, Magnifier, Trash2 } from "reicon-vue";
import AgentLogo from "../features/chat/AgentLogo.vue";
import { useAgentsStore } from "../features/chat/agents/agents-store";
import { useChatsStore, type Chat } from "../features/chat/chats-store";
import type { Match } from "../features/project/api";
import { searchChats } from "../features/project/kraken-api";
import { baseName, useProjectStore } from "../features/project/project-store";
import { useTerminalsStore } from "../features/terminal/terminals-store";
import { clockTime, dayGroup, shortAge } from "../lib/age";
import { hasMainModifier, shortcutLabel } from "../lib/platform";
import { useSettingsStore } from "../lib/settings";
import ConfirmDialog from "../ui/ConfirmDialog.vue";
import IconButton from "../ui/IconButton.vue";
import { inGroups } from "../ui/list-groups";
import MenuPicker from "../ui/MenuPicker.vue";

/** The chats that were put away, of all projects. */
const emit = defineEmits<{ chat: []; settings: [] }>();

const ALL = "all";
/** One letter is in every chat. */
const SHORTEST_TEXT = 2;
const SEARCH_DELAY = 120;

const store = useProjectStore();
const chats = useChatsStore();
const agents = useAgentsStore();
const terminals = useTerminalsStore();
const settings = useSettingsStore();
const id = useId();
const field = useTemplateRef<HTMLInputElement>("field");
const list = useTemplateRef<HTMLElement>("list");

const nameOf = (path: string) => store.places.find((place) => place.path === path)?.name ?? baseName(path);
const archived = computed(() => {
  const there = new Set(store.places.filter(({ isMissing }) => !isMissing).map(({ path }) => path));
  return chats.archivedChats().filter(({ project }) => there.has(project));
});

const wantedProject = shallowRef(ALL);
const projects = computed(() => [
  { value: ALL, label: "All projects" },
  ...[...new Set(archived.value.map(({ project }) => project))].map((path) => ({ value: path, label: nameOf(path) })),
]);
/** The last one of a project can leave while only that project is listed. */
const project = computed({
  get: () => (projects.value.some(({ value }) => value === wantedProject.value) ? wantedProject.value : ALL),
  set: (value) => (wantedProject.value = value),
});

const query = shallowRef("");
const problem = shallowRef("");
/** Where the words of the search were said, by the id of the chat. */
const said = shallowRef<ReadonlyMap<string, Match>>(new Map());
watch(
  () => query.value.trim(),
  (text, _, onCleanup) => {
    said.value = new Map();
    problem.value = "";
    if (text.length < SHORTEST_TEXT) return;
    let isOver = false;
    const timer = window.setTimeout(async () => {
      try {
        const found = await searchChats([...new Set(archived.value.map(({ project }) => project))], text);
        if (!isOver) said.value = new Map(found.map(({ chat, match }) => [chat, match]));
      } catch (reason) {
        if (!isOver) problem.value = String(reason);
      }
    }, SEARCH_DELAY);
    onCleanup(() => {
      isOver = true;
      window.clearTimeout(timer);
    });
  },
);

const rows = computed(() => {
  const text = query.value.trim().toLowerCase();
  const now = Date.now();
  return archived.value
    .filter((chat) => project.value === ALL || chat.project === project.value)
    .filter(
      (chat) =>
        !text || `${chat.title} ${nameOf(chat.project)}`.toLowerCase().includes(text) || said.value.has(chat.id),
    )
    .map((chat) => ({ chat, group: dayGroup(chat.updatedAt, now) }));
});
const groups = computed(() => inGroups(rows.value));

const activeId = shallowRef("");
const activeIndex = computed(() =>
  Math.max(
    0,
    rows.value.findIndex(({ chat }) => chat.id === activeId.value),
  ),
);
watch([query, project], () => (activeId.value = ""));
watch(
  activeIndex,
  (index) => {
    // The first one also shows the name of its group.
    if (index === 0) list.value?.scrollTo({ top: 0 });
    else list.value?.querySelector("[aria-selected=true]")?.scrollIntoView({ block: "nearest" });
  },
  { flush: "post" },
);

async function open(chat: Chat) {
  await store.open(chat.project);
  if (store.openPath !== chat.project) return;
  chats.open(chat.id);
  if (said.value.has(chat.id)) chats.wanted = { chat: chat.id, text: query.value.trim() };
  emit("chat");
}

/** The last one that went back to the sessions, so that the user can follow it or put it away again. */
const restored = shallowRef<Chat | null>(null);
function restore(chat: Chat) {
  // The next one takes its place, also for the keyboard.
  activeId.value = (rows.value[activeIndex.value + 1] ?? rows.value[activeIndex.value - 1])?.chat.id ?? "";
  void chats.setArchived(chat.id, false);
  restored.value = chat;
}
function undoRestore() {
  if (restored.value) void chats.setArchived(restored.value.id, true);
  restored.value = null;
}

const removing = shallowRef<Chat | null>(null);
async function remove() {
  const chat = removing.value;
  removing.value = null;
  if (!chat) return;
  const worktree = chats.ownWorktree(chat);
  if (worktree) await terminals.closeAll(worktree);
  chats.remove(chat.id);
  field.value?.focus();
}

function handleKey(event: KeyboardEvent) {
  if (event.isComposing) return;
  const { length } = rows.value;
  const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
  const chat = rows.value[activeIndex.value]?.chat;
  if (step !== 0 && length > 0) activeId.value = rows.value[(activeIndex.value + step + length) % length].chat.id;
  else if (event.key === "Enter" && chat && hasMainModifier(event)) restore(chat);
  else if (event.key === "Enter" && chat) void open(chat);
  else if (event.key === "Escape" && query.value) query.value = "";
  else if (event.key === "Escape") emit("chat");
  else return;
  event.preventDefault();
}

const ruleText = computed(() =>
  settings.archivesChatsAfter === "never"
    ? "Chats only come here when you archive them."
    : `Chats come here after ${settings.archivesChatsAfter} days without activity.`,
);

onMounted(() => field.value?.focus({ preventScroll: true }));
</script>

<template>
  <section class="page" aria-label="Archive">
    <header class="head">
      <h1 class="heading">Archive</h1>
      <p v-if="archived.length > 0" class="rule">
        {{ ruleText }} <button type="button" class="back change" @click="emit('settings')">Change</button>
      </p>
    </header>

    <div v-if="archived.length > 0" class="top">
      <label class="search">
        <Magnifier :size="16" aria-hidden="true" />
        <input
          ref="field"
          v-model="query"
          class="field"
          type="text"
          role="combobox"
          placeholder="Search archived chats"
          aria-label="Search archived chats and their messages"
          aria-expanded="true"
          :aria-controls="id"
          :aria-activedescendant="rows.length > 0 ? `${id}-${activeIndex}` : undefined"
          autocomplete="off"
          spellcheck="false"
          @keydown="handleKey"
        />
      </label>
      <MenuPicker v-if="projects.length > 2" v-model="project" :options="projects" label="Project" />
    </div>

    <p v-if="problem || chats.error" class="note problem" role="alert">{{ problem || chats.error }}</p>

    <!-- Pressing the mouse here must not take the focus out of the search. -->
    <div :id="id" ref="list" class="list" role="listbox" aria-label="Archived chats" @mousedown.prevent>
      <div v-for="group in groups" :key="group.title" role="group" :aria-label="group.title">
        <p class="group-name" role="presentation">
          {{ group.title }} <span class="count">{{ group.rows.length }}</span>
        </p>
        <div
          v-for="{ row, index } in group.rows"
          :id="`${id}-${index}`"
          :key="row.chat.id"
          class="entry rich"
          :class="{ active: index === activeIndex }"
          role="option"
          :aria-selected="index === activeIndex"
          :title="row.chat.title"
          @mousemove="activeId = row.chat.id"
          @click="open(row.chat)"
        >
          <AgentLogo class="logo" :agent="row.chat.setup.agent" :size="16" />
          <span class="lines">
            <span class="title">{{ row.chat.title }}</span>
            <span v-if="said.get(row.chat.id)" class="second">
              <span class="long"
                >{{ said.get(row.chat.id)!.before }}<mark class="found">{{ said.get(row.chat.id)!.found }}</mark
                >{{ said.get(row.chat.id)!.after }}</span
              >
            </span>
            <span v-else class="second">
              <span class="long">{{ nameOf(row.chat.project) }}</span>
              <span class="long">{{ row.chat.setup.model?.name ?? agents.agentOf(row.chat.setup).name }}</span>
              <span v-if="row.chat.worktree" class="tag">Worktree</span>
              <span v-if="row.chat.archivedByItself" :title="clockTime(row.chat.archivedByItself)">
                Archived by itself
              </span>
            </span>
          </span>
          <IconButton
            small
            class="delete"
            tabindex="-1"
            :icon="Trash2"
            :label="`Delete ${row.chat.title}`"
            @click.stop="removing = row.chat"
          />
          <span class="end">
            <button type="button" class="go" tabindex="-1" @click.stop="restore(row.chat)">Restore</button>
            <span class="age">{{ shortAge(row.chat.updatedAt, Date.now()) }}</span>
          </span>
        </div>
      </div>
      <div v-if="rows.length === 0" class="nothing">
        <Archive :size="24" aria-hidden="true" />
        <p v-if="archived.length > 0">No archived chat matches “{{ query.trim() }}”.</p>
        <p v-else>
          Nothing is archived. {{ ruleText }}
          <button type="button" class="back change" @click="emit('settings')">Change</button>
        </p>
      </div>
    </div>

    <footer class="footer">
      <span class="hint" role="status">
        <template v-if="restored && !restored.isArchived">
          “{{ restored.title }}” is back in your sessions.
          <button type="button" class="back change" @click="undoRestore">Undo</button>
        </template>
      </span>
      <span v-if="rows.length > 0" class="keys" aria-hidden="true">
        <span><kbd>↑</kbd><kbd>↓</kbd> Choose</span>
        <span><kbd>↵</kbd> Open</span>
        <span
          ><kbd>{{ shortcutLabel("↵") }}</kbd> Restore</span
        >
      </span>
    </footer>

    <ConfirmDialog
      v-if="removing"
      title="Delete this chat?"
      confirm-label="Delete chat"
      is-danger
      @confirm="remove"
      @cancel="removing = null"
    >
      <strong>{{ removing.title }}</strong> goes to the Trash.
      <template v-if="chats.ownWorktree(removing)">
        Its worktree is removed too, unless it has changes that are not committed. The branch stays.
      </template>
    </ConfirmDialog>
  </section>
</template>

<style scoped src="../ui/list-page.css"></style>
<style scoped src="../ui/rich-rows.css"></style>
<style scoped>
.page {
  width: 100%;
}

.head {
  display: flex;
  flex: none;
  flex-wrap: wrap;
  align-items: baseline;
  justify-content: space-between;
  gap: var(--space-1) var(--space-4);
  padding: 0 var(--space-3) var(--space-3);
}

.heading {
  margin: 0;
  font-size: 20px;
  font-weight: 600;
  letter-spacing: -0.02em;
}

.rule {
  margin: 0;
  color: var(--text-tertiary);
  font-size: 12px;
}

.change {
  color: var(--text-secondary);
  text-decoration: underline;
  text-underline-offset: 3px;
}

.top {
  display: flex;
  flex: none;
  align-items: center;
  gap: var(--space-3);
  padding-right: var(--space-3);
}

.search {
  flex: 1;
  min-width: 0;
}

.logo {
  flex: none;
}

.found {
  border-radius: 3px;
  background: var(--bg-match);
  color: var(--text-primary);
}

.entry:not(.active) > .delete {
  visibility: hidden;
}
</style>
