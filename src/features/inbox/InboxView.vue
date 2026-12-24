<script setup lang="ts">
import { computed, onMounted, shallowRef, useId, useTemplateRef, watch } from "vue";
import { Eye, Magnifier, MessageText, RecordCircle3, TriangleWarning, X } from "reicon-vue";
import { shortAge } from "../../lib/age";
import AgentLogo from "../chat/AgentLogo.vue";
import { useChatsStore, type Chat } from "../chat/chats-store";
import { useDraftStore } from "../chat/composer/draft-store";
import type { UserMessage } from "../chat/conversation";
import { useWorktreesStore } from "../chat/worktrees-store";
import { githubOf } from "../git/github-api";
import { useGithubStore } from "../git/github-store";
import { baseName, useProjectStore } from "../project/project-store";
import { useInboxStore, type Task } from "./inbox-store";

/** What waits for the user, in all projects. Each row leads to a chat that is ready for it. */
const emit = defineEmits<{ chat: [] }>();

const inbox = useInboxStore();
const chats = useChatsStore();
const drafts = useDraftStore();
const projects = useProjectStore();
const worktrees = useWorktreesStore();
const github = useGithubStore();
const id = useId();
const field = useTemplateRef<HTMLInputElement>("field");
const list = useTemplateRef<HTMLElement>("list");

const WHYS = {
  review: { group: "Reviews", text: "Asks for your review", icon: Eye, tone: "" },
  failed: { group: "Your pull requests", text: "Checks failed", icon: X, tone: "bad" },
  conflicts: { group: "Your pull requests", text: "Has conflicts", icon: TriangleWarning, tone: "warn" },
  changes: { group: "Your pull requests", text: "Changes requested", icon: MessageText, tone: "warn" },
  issue: { group: "Your issues", text: "", icon: RecordCircle3, tone: "" },
};
const GROUPS = ["Sessions", "Your pull requests", "Reviews", "Your issues"];

interface Row {
  key: string;
  group: string;
  title: string;
  about: string;
  time: number;
  chat?: Chat;
  task?: Task;
}

const nameOf = (path: string) => projects.projects.find((project) => project.path === path)?.name ?? baseName(path);

function chatRow(chat: Chat): Row {
  const state = chats.isWaiting(chat) ? "Needs your answer" : chat.unseen === "failed" ? "Could not finish" : "Is done";
  const about = `${nameOf(chat.project)} · ${state}`;
  return { key: chat.id, group: "Sessions", title: chat.title, about, time: chat.updatedAt, chat };
}

function taskRow(task: Task): Row {
  const { group, text } = WHYS[task.why];
  const about = [`${nameOf(task.project)} #${task.number}`, text].filter(Boolean).join(" · ");
  return { key: task.url, group, title: task.title, about, time: Date.parse(task.updatedAt), task };
}

const all = computed(() =>
  [...inbox.waitingChats.map(chatRow), ...inbox.tasks.map(taskRow)].sort(
    (a, b) => GROUPS.indexOf(a.group) - GROUPS.indexOf(b.group),
  ),
);
const query = shallowRef("");
const rows = computed(() => {
  const wanted = query.value.trim().toLowerCase();
  return all.value.filter(({ title, about }) => `${title} ${about}`.toLowerCase().includes(wanted));
});

/** A key and not a position, because answers that come later add rows above it. */
const activeKey = shallowRef("");
const activeIndex = computed(() =>
  Math.max(
    0,
    rows.value.findIndex(({ key }) => key === activeKey.value),
  ),
);
watch(query, () => (activeKey.value = ""));
watch(
  activeIndex,
  (index) => {
    // The first one also shows the name of its group.
    if (index === 0) list.value?.scrollTo({ top: 0 });
    else list.value?.querySelector("[aria-selected=true]")?.scrollIntoView({ block: "nearest" });
  },
  { flush: "post" },
);

const opening = shallowRef<string | null>(null);
const problem = shallowRef("");

async function open(row: Row) {
  if (opening.value) return;
  opening.value = row.key;
  problem.value = "";
  try {
    if (row.chat) await openChat(row.chat);
    else if (row.task) await begin(row.task);
    emit("chat");
  } catch (reason) {
    problem.value = String(reason).replace(/^(Error|GitHub|Git: (error|fatal)): /, "");
  } finally {
    opening.value = null;
  }
}

async function openProject(path: string) {
  await projects.open(path);
  if (projects.openPath !== path) throw new Error(projects.error ?? "This project could not be opened.");
}

async function openChat({ id, project }: Chat) {
  await openProject(project);
  chats.open(id);
}

/** Makes a chat with the first message in its box. The user reads it, and sends it. */
async function begin(task: Task) {
  const { project, number, title, url, why } = task;
  const link = { kind: "issue" as const, id: url, label: `#${number} ${title}` };
  let content: UserMessage["content"] = ["Work on ", link, "."];
  let place = project;
  if (why !== "issue") {
    const made = await githubOf(project).checkOut(number);
    // The branch can be open in the project itself, and Git allows no second place.
    if (made.path !== project) place = worktrees.settle(made);
    if (why === "failed") content = [await githubOf(made.path).failures()];
    else if (why === "changes") content = [await githubOf(made.path).comments()];
    else if (why === "conflicts") content = ["Bring the main branch into ", link, " and resolve the conflicts."];
    else content = ["Review the pull request ", link, ". Tell me what is wrong or risky, and change nothing."];
  }
  await openProject(project);
  if (place === project) chats.create(project);
  else chats.createIn(project, place);
  if (chats.active) drafts.append(chats.active.id, content);
}

function handleKey(event: KeyboardEvent) {
  if (event.isComposing) return;
  const { length } = rows.value;
  const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
  const row = rows.value[activeIndex.value];
  if (step !== 0 && length > 0) activeKey.value = rows.value[(activeIndex.value + step + length) % length].key;
  else if (event.key === "Enter" && event.shiftKey && row?.task) void github.openPage(row.task.url);
  else if (event.key === "Enter" && row) void open(row);
  else if (event.key === "Escape" && query.value) query.value = "";
  else if (event.key === "Escape") emit("chat");
  else return;
  event.preventDefault();
}

// What comes while the page is open is seen too.
watch(() => inbox.tasks, inbox.markSeen, { immediate: true });
onMounted(() => {
  void inbox.look();
  field.value?.focus({ preventScroll: true });
});
</script>

<template>
  <section class="page" aria-label="Needs you">
    <label class="search">
      <Magnifier :size="16" aria-hidden="true" />
      <input
        ref="field"
        v-model="query"
        class="field"
        type="text"
        role="combobox"
        placeholder="Needs you"
        aria-label="Search what needs you"
        aria-expanded="true"
        :aria-controls="id"
        :aria-activedescendant="rows.length > 0 ? `${id}-${activeIndex}` : undefined"
        autocomplete="off"
        spellcheck="false"
        @keydown="handleKey"
      />
    </label>

    <p v-if="problem" class="note problem" role="alert">{{ problem }}</p>

    <!-- Pressing the mouse here must not take the focus out of the search. -->
    <div :id="id" ref="list" class="list" role="listbox" aria-label="Needs you" @mousedown.prevent>
      <template v-for="(row, i) in rows" :key="row.key">
        <p v-if="row.group !== rows[i - 1]?.group" class="group" role="presentation">{{ row.group }}</p>
        <div
          :id="`${id}-${i}`"
          class="entry"
          :class="{ active: i === activeIndex }"
          role="option"
          :aria-selected="i === activeIndex"
          :title="row.title"
          @mousemove="activeKey = row.key"
          @click="open(row)"
        >
          <AgentLogo v-if="row.chat" class="mark" :agent="row.chat.setup.agent" :size="16" />
          <component
            :is="WHYS[row.task.why].icon"
            v-else-if="row.task"
            class="mark"
            :class="WHYS[row.task.why].tone"
            :size="16"
            aria-hidden="true"
          />
          <span class="title">{{ row.title }}</span>
          <span class="about">{{ row.about }}</span>
          <span class="age">{{ opening === row.key ? "Opening…" : shortAge(row.time, Date.now()) }}</span>
        </div>
      </template>

      <p v-if="rows.length === 0 && query" class="note">Nothing matches “{{ query.trim() }}”.</p>
      <p v-else-if="rows.length === 0 && !inbox.isLooking" class="note">
        Nothing needs you now. Sessions with a question, reviews, failed checks and your issues show here.
      </p>
      <p v-if="inbox.isLooking" class="note" role="status">Asking GitHub…</p>
      <p v-for="text in inbox.problems" :key="text" class="note">{{ text }}</p>
    </div>

    <footer class="footer">
      <span class="hint">Opens a chat with a first message. You send it.</span>
      <span class="keys" aria-hidden="true">
        <span><kbd>↑</kbd><kbd>↓</kbd> Choose</span>
        <span><kbd>↵</kbd> Open</span>
        <span><kbd>⇧</kbd><kbd>↵</kbd> On GitHub</span>
      </span>
      <button type="button" class="back" @click="emit('chat')"><kbd>esc</kbd> Back</button>
    </footer>
  </section>
</template>

<style scoped src="../../ui/list-page.css"></style>
<style scoped>
.group {
  margin: 0;
  padding: var(--space-4) var(--space-3) var(--space-1);
  color: var(--text-tertiary);
  font-size: 12px;
}

.group:first-child {
  padding-top: var(--space-2);
}

.mark {
  flex: none;
  color: var(--text-tertiary);
}

.mark.bad {
  color: var(--text-danger);
}

.mark.warn {
  color: var(--text-warning);
}

.about {
  flex: none;
  max-width: 45%;
  overflow: hidden;
  color: var(--text-tertiary);
  font-size: 12px;
  text-overflow: ellipsis;
  white-space: nowrap;
}
</style>
