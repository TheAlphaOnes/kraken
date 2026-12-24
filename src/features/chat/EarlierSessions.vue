<script setup lang="ts">
import { computed, onMounted, reactive, shallowRef, useTemplateRef } from "vue";
import { ArrowLeft, Magnifier } from "reicon-vue";
import { shortAge } from "../../lib/age";
import IconButton from "../../ui/IconButton.vue";
import AgentLogo from "./AgentLogo.vue";
import type { Agent, PastSession } from "./agents/agent";
import { useAgentsStore } from "./agents/agents-store";
import { useChatsStore } from "./chats-store";

/** The sessions that the agents already have for a project, to go on with one of them. */
const { project } = defineProps<{ project: string }>();
const emit = defineEmits<{ close: [] }>();

const agents = useAgentsStore();
const chats = useChatsStore();
const field = useTemplateRef<HTMLInputElement>("field");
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

const shown = computed(() => {
  const wanted = query.value.trim().toLowerCase();
  return found.value.filter(({ agent, session }) => `${session.title} ${agent.name}`.toLowerCase().includes(wanted));
});

async function goOn({ agent, session }: Item) {
  if (opening.value) return;
  opening.value = session.id;
  problem.value = "";
  try {
    await chats.continueSession(project, agent, session);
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
  <section class="scroll" aria-labelledby="earlier-title" @keydown.esc="emit('close')">
    <div class="page">
      <header class="header">
        <IconButton class="back" :icon="ArrowLeft" label="Back" @click="emit('close')" />
        <h1 id="earlier-title" class="heading">Continue a session</h1>
      </header>

      <label class="search">
        <Magnifier :size="16" aria-hidden="true" />
        <input
          ref="field"
          v-model="query"
          class="field"
          type="text"
          placeholder="Search sessions"
          aria-label="Search sessions"
          autocomplete="off"
          spellcheck="false"
          @keydown.esc.stop="query ? (query = '') : emit('close')"
        />
      </label>

      <p v-if="problem" class="note problem" role="alert">{{ problem }}</p>

      <ul v-if="shown.length > 0" class="list">
        <li v-for="item in shown" :key="`${item.agent.id} ${item.session.id}`">
          <button
            type="button"
            class="session"
            :class="{ opening: opening === item.session.id }"
            :disabled="opening !== null"
            :title="item.session.title"
            @click="goOn(item)"
          >
            <AgentLogo class="logo" :agent="item.agent.id" :icon="item.agent.icon" :size="16" />
            <span class="title">{{ item.session.title }}</span>
            <span class="age">
              {{ opening === item.session.id ? "Opening…" : shortAge(item.session.updatedAt, now) }}
            </span>
          </button>
        </li>
      </ul>

      <p v-if="asking.size > 0" class="note" role="status">Asking {{ [...asking].join(", ") }}…</p>
      <p v-else-if="found.length === 0" class="note">
        No agent has another session in this folder. One that you begin in a terminal shows here.
      </p>
      <p v-else-if="shown.length === 0" class="note">No session matches “{{ query.trim() }}”.</p>
      <p v-else class="note">If a session is still open in a terminal, close it there first.</p>
      <p v-for="failure in failures" :key="failure" class="note">{{ failure }}</p>
    </div>
  </section>
</template>

<style scoped>
.scroll {
  height: 100%;
  overflow-y: auto;
}

.page {
  max-width: var(--composer-width);
  margin-inline: auto;
  padding: var(--space-6) var(--space-6) calc(var(--bottom-bar-clearance) + var(--space-4));
  font-size: var(--text-small);
}

.header {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  min-height: var(--control-size);
  padding-bottom: var(--space-6);
}

/* Puts the arrow, not its hover background, on the line of the page. */
.back {
  margin-left: -7px;
}

.heading {
  margin: 0;
  font-size: 20px;
  font-weight: 600;
  letter-spacing: -0.02em;
}

.search {
  display: flex;
  align-items: center;
  gap: var(--space-3);
  height: 40px;
  padding-inline: var(--space-3);
  border-radius: var(--radius-medium);
  background: var(--bg-hover);
  color: var(--text-tertiary);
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
  color: var(--text-tertiary);
}

.list {
  display: grid;
  gap: 2px;
  margin: var(--space-4) 0 0;
  padding: 0;
  list-style: none;
}

.session {
  display: flex;
  align-items: center;
  gap: var(--space-3);
  width: 100%;
  height: 40px;
  padding-inline: var(--space-3);
  border: 0;
  border-radius: var(--radius-medium);
  background: none;
  color: var(--text-primary);
  font: inherit;
  text-align: left;
  transition: background-color var(--duration-fast) var(--ease-out);
}

.session:is(:hover, .opening) {
  background: var(--bg-hover);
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
  margin: var(--space-4) var(--space-3) 0;
  color: var(--text-tertiary);
  font-size: 12px;
}

.note + .note {
  margin-top: var(--space-1);
}

.problem {
  color: var(--text-danger);
}
</style>
