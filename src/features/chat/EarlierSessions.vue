<script setup lang="ts">
import { computed, onMounted, reactive, shallowRef, useId, useTemplateRef, watch } from "vue";
import { Magnifier } from "reicon-vue";
import { shortAge } from "../../lib/age";
import AgentLogo from "./AgentLogo.vue";
import type { Agent, PastSession } from "./agents/agent";
import { useAgentsStore } from "./agents/agents-store";
import { useChatsStore } from "./chats-store";

/** The sessions that the agents already have for a project, to go on with one of them. */
const { project } = defineProps<{ project: string }>();
const emit = defineEmits<{ close: [] }>();

const agents = useAgentsStore();
const chats = useChatsStore();
const id = useId();
const field = useTemplateRef<HTMLInputElement>("field");
const list = useTemplateRef<HTMLElement>("list");
const query = shallowRef("");
const problem = shallowRef("");
/** The id of the session that is being opened. */
const opening = shallowRef<string | null>(null);

interface Item {
  agent: Agent;
  session: PastSession;
}

const found = shallowRef<Item[]>([]);
/** The names of the agents that did not answer yet. */
const asking = reactive(new Set<string>());
const failures = reactive<string[]>([]);
const now = Date.now();

const textOf = (reason: unknown) => (reason instanceof Error ? reason.message : String(reason));

async function ask(agent: Agent) {
  asking.add(agent.name);
  try {
    const sessions = await agent.pastSessions(project);
    const items = sessions
      .filter((session) => !chats.hasSession(project, agent, session))
      .map((session) => ({ agent, session }));
    found.value = [...found.value, ...items].sort((a, b) => b.session.updatedAt - a.session.updatedAt);
  } catch (reason) {
    const text = textOf(reason);
    failures.push(text.startsWith(agent.name) ? text : `${agent.name}: ${text}`);
  } finally {
    asking.delete(agent.name);
  }
}

/** The agents to choose from. Null is all of them. */
const filters = computed(() => {
  const owners = agents.all.filter((agent) => found.value.some((item) => item.agent.id === agent.id));
  return owners.length > 1 ? [null, ...owners] : [];
});
const filter = shallowRef<string | null>(null);

const today = new Date(now).setHours(0, 0, 0, 0);
const DAY = 24 * 60 * 60 * 1000;

function groupOf(time: number): string {
  if (time >= today) return "Today";
  if (time >= today - DAY) return "Yesterday";
  return time >= today - 7 * DAY ? "Last 7 days" : "Older";
}

const shown = computed(() => {
  const wanted = query.value.trim().toLowerCase();
  return found.value
    .filter(({ agent }) => !filter.value || agent.id === filter.value)
    .filter(({ agent, session }) => `${session.title} ${agent.name}`.toLowerCase().includes(wanted))
    .map((item) => ({
      ...item,
      key: `${item.agent.id} ${item.session.id}`,
      group: groupOf(item.session.updatedAt),
    }));
});

/** A key and not a position, because agents that answer later add rows above it. */
const activeKey = shallowRef("");
const activeIndex = computed(() =>
  Math.max(
    0,
    shown.value.findIndex(({ key }) => key === activeKey.value),
  ),
);

function handleKey(event: KeyboardEvent) {
  if (event.isComposing) return;
  const { length } = shown.value;
  const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
  const filterStep = event.key === "ArrowRight" ? 1 : event.key === "ArrowLeft" ? -1 : 0;
  const item = shown.value[activeIndex.value];
  if (step !== 0 && length > 0) activeKey.value = shown.value[(activeIndex.value + step + length) % length].key;
  else if (filterStep !== 0 && !query.value && filters.value.length > 0) stepFilter(filterStep);
  else if (event.key === "Enter" && item) void goOn(item);
  else if (event.key === "Escape" && query.value) query.value = "";
  else if (event.key === "Escape") emit("close");
  else return;
  event.preventDefault();
}

function stepFilter(step: number) {
  const ids = filters.value.map((agent) => agent?.id ?? null);
  filter.value = ids[(ids.indexOf(filter.value) + step + ids.length) % ids.length];
}

watch([query, filter], () => (activeKey.value = ""));
watch(
  activeIndex,
  (index) => {
    // The first one also shows the name of its group.
    if (index === 0) list.value?.scrollTo({ top: 0 });
    else list.value?.querySelector("[aria-selected=true]")?.scrollIntoView({ block: "nearest" });
  },
  { flush: "post" },
);

async function goOn({ agent, session }: Item) {
  if (opening.value) return;
  opening.value = session.id;
  problem.value = "";
  try {
    await chats.resumeSession(project, agent, session);
  } catch (reason) {
    problem.value = `Could not open “${session.title}”: ${textOf(reason)}`;
  } finally {
    opening.value = null;
  }
}

agents.all.forEach(ask);
onMounted(() => field.value?.focus({ preventScroll: true }));
</script>

<template>
  <section class="page" aria-label="Resume a session">
    <label class="search">
      <Magnifier :size="16" aria-hidden="true" />
      <input
        ref="field"
        v-model="query"
        class="field"
        type="text"
        role="combobox"
        placeholder="Resume a session"
        aria-label="Search sessions to resume"
        aria-expanded="true"
        :aria-controls="id"
        :aria-activedescendant="shown.length > 0 ? `${id}-${activeIndex}` : undefined"
        autocomplete="off"
        spellcheck="false"
        @keydown="handleKey"
      />
    </label>

    <!-- Pressing the mouse here must not take the focus out of the search. -->
    <div v-if="filters.length > 0" class="filters" role="group" aria-label="Agent" @mousedown.prevent>
      <button
        v-for="agent in filters"
        :key="agent?.id ?? ''"
        type="button"
        class="filter"
        tabindex="-1"
        :aria-pressed="filter === (agent?.id ?? null)"
        @click="filter = agent?.id ?? null"
      >
        <AgentLogo v-if="agent" :agent="agent.id" :size="14" />
        {{ agent?.name ?? "All" }}
      </button>
    </div>

    <p v-if="problem" class="note problem" role="alert">{{ problem }}</p>

    <div :id="id" ref="list" class="list" role="listbox" aria-label="Sessions" @mousedown.prevent>
      <template v-for="(item, i) in shown" :key="item.key">
        <p v-if="item.group !== shown[i - 1]?.group" class="group" role="presentation">{{ item.group }}</p>
        <div
          :id="`${id}-${i}`"
          class="session"
          :class="{ active: i === activeIndex }"
          role="option"
          :aria-selected="i === activeIndex"
          :title="item.session.title"
          @mousemove="activeKey = item.key"
          @click="goOn(item)"
        >
          <AgentLogo class="logo" :agent="item.agent.id" :size="16" />
          <span class="title">{{ item.session.title }}</span>
          <span class="age">
            {{ opening === item.session.id ? "Opening…" : shortAge(item.session.updatedAt, now) }}
          </span>
        </div>
      </template>

      <p v-if="asking.size > 0" class="note" role="status">Asking {{ [...asking].join(", ") }}…</p>
      <p v-else-if="found.length === 0" class="note">
        No agent has another session in this folder. One that you begin in a terminal shows here.
      </p>
      <p v-else-if="shown.length === 0" class="note">No session matches “{{ query.trim() }}”.</p>
      <p v-for="failure in failures" :key="failure" class="note">{{ failure }}</p>
    </div>

    <footer class="footer">
      <span class="hint">Close it in the terminal first, if it is still open there.</span>
      <span class="keys" aria-hidden="true">
        <span v-if="filters.length > 0 && !query"><kbd>←</kbd><kbd>→</kbd> Agent</span>
        <span><kbd>↑</kbd><kbd>↓</kbd> Choose</span>
        <span><kbd>↵</kbd> Resume</span>
      </span>
      <button type="button" class="back" @click="emit('close')"><kbd>esc</kbd> Back</button>
    </footer>
  </section>
</template>

<style scoped>
.page {
  display: flex;
  flex-direction: column;
  max-width: calc(var(--composer-width) + 2 * var(--space-3));
  height: 100%;
  margin-inline: auto;
  padding: var(--space-6) var(--space-3) calc(var(--bottom-bar-clearance) - var(--space-1));
  font-size: var(--text-small);
}

.search {
  display: flex;
  flex: none;
  align-items: center;
  gap: var(--space-3);
  height: 48px;
  padding-inline: var(--space-3);
  color: var(--text-tertiary);
}

/* The list shows where the keyboard is, and the caret where the text goes. */
.field {
  flex: 1;
  min-width: 0;
  padding: 0;
  border: 0;
  outline: none;
  background: none;
  color: var(--text-primary);
  font: inherit;
  font-size: var(--text-heading);
}

.field::placeholder {
  color: var(--text-tertiary);
}

.filters {
  display: flex;
  flex: none;
  flex-wrap: wrap;
  gap: var(--space-1);
  padding: var(--space-1) var(--space-1) 0;
}

.filter {
  display: flex;
  align-items: center;
  gap: 6px;
  height: 28px;
  padding-inline: 10px;
  border: 0;
  border-radius: var(--radius-medium);
  background: none;
  color: var(--text-tertiary);
  font: inherit;
  font-size: 12px;
  transition:
    background-color var(--duration-fast) var(--ease-out),
    color var(--duration-fast) var(--ease-out);
}

.filter:hover {
  color: var(--text-primary);
}

.filter[aria-pressed="true"] {
  background: var(--bg-selected);
  color: var(--text-primary);
}

.list {
  flex: 1;
  min-height: 0;
  margin-top: var(--space-2);
  overflow-y: auto;
  overscroll-behavior: contain;
}

.group {
  margin: 0;
  padding: var(--space-4) var(--space-3) var(--space-1);
  color: var(--text-tertiary);
  font-size: 12px;
}

.group:first-child {
  padding-top: var(--space-2);
}

.session {
  display: flex;
  align-items: center;
  gap: var(--space-3);
  height: 36px;
  padding-inline: var(--space-3);
  border-radius: var(--radius-medium);
  color: var(--text-secondary);
}

.session.active {
  background: var(--bg-selected);
  color: var(--text-primary);
}

.logo {
  flex: none;
}

.title {
  flex: 1;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.age {
  color: var(--text-tertiary);
  font-size: 12px;
  font-variant-numeric: tabular-nums;
}

.note {
  margin: 0;
  padding: var(--space-3) var(--space-3) 0;
  color: var(--text-tertiary);
  font-size: 12px;
}

.problem {
  color: var(--text-danger);
}

.footer {
  display: flex;
  flex: none;
  align-items: center;
  gap: var(--space-4);
  padding: var(--space-2) var(--space-3);
  color: var(--text-tertiary);
  font-size: 12px;
}

.hint {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.keys {
  display: flex;
  flex: none;
  gap: var(--space-4);
}

.back {
  flex: none;
  padding: 0;
  border: 0;
  background: none;
  color: inherit;
  font: inherit;
  transition: color var(--duration-fast) var(--ease-out);
}

.back:hover {
  color: var(--text-primary);
}

kbd {
  display: inline-block;
  min-width: 18px;
  margin-right: var(--space-1);
  padding-inline: var(--space-1);
  border-radius: var(--radius-small);
  background: var(--bg-hover);
  color: var(--text-secondary);
  font: 11px/18px var(--font-ui);
  text-align: center;
}
</style>
