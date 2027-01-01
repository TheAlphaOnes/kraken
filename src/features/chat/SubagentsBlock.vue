<script setup lang="ts">
import { computed, shallowRef, watch } from "vue";
import { formatDuration } from "../../lib/age";
import { ChevronDown, X } from "reicon-vue";
import { useClock } from "../../lib/clock";
import IconButton from "../../ui/IconButton.vue";
import AgentLogo from "./AgentLogo.vue";
import { useAgentsStore } from "./agents/agents-store";
import BrailleLoader from "./BrailleLoader.vue";
import { runningStep, secondsOf, type Subagent } from "./conversation";

const { agents, provider } = defineProps<{
  agents: Subagent[];
  /** The id of the agent that started them, such as "claude". */
  provider: string;
}>();
const store = useAgentsStore();
const emit = defineEmits<{ open: [id: string]; stop: [id: string] }>();

const MOST_FACES = 3;
/** The logo already tells the agent, so its name stands in only for an unknown model. */
const setupOf = (agent: Subagent) =>
  store.setupText(agent.provider ?? provider, agent.model, agent.effort) || agent.agent;

const count = (status: Subagent["status"]) => agents.filter((agent) => agent.status === status).length;

const working = computed(() => count("running"));
/** It opens when they begin, and only the user closes it, so that nothing moves while they read. */
const isOpen = shallowRef(working.value > 0);
watch(
  () => working.value > 0,
  (isWorking) => isWorking && (isOpen.value = true),
);
const failed = computed(() => count("failed"));
const now = useClock(() => working.value > 0);
const faces = computed(() => agents.slice(0, MOST_FACES));
</script>

<template>
  <!-- Open while they work, because then the user wants to see what each one does. -->
  <details class="subagents" :open="isOpen" @toggle="isOpen = ($event.target as HTMLDetailsElement).open">
    <summary class="summary">
      <span class="faces" aria-hidden="true">
        <span v-for="agent in faces" :key="agent.id" class="face">
          <AgentLogo :agent="agent.provider ?? provider" :size="13" />
        </span>
        <span v-if="agents.length > MOST_FACES" class="face">+{{ agents.length - MOST_FACES }}</span>
      </span>
      <span class="heading">
        <span class="title">{{ agents.length }} subagent{{ agents.length === 1 ? "" : "s" }}</span>
        <span v-if="working > 0" class="state">{{ working }} working</span>
        <span v-else-if="failed > 0" class="state failed">{{ failed }} failed</span>
        <span v-else class="state">All done</span>
      </span>
      <span class="time">{{ formatDuration(secondsOf(agents, now)) }}</span>
      <ChevronDown class="chevron" :size="14" aria-hidden="true" />
    </summary>
    <ul class="list">
      <li v-for="agent in agents" :key="agent.id" class="item">
        <button type="button" class="agent" :title="`Open the work of “${agent.task}”`" @click="emit('open', agent.id)">
          <AgentLogo class="logo" :agent="agent.provider ?? provider" :size="13" />
          <span class="task">{{ agent.task }}</span>
          <span class="name">{{ (agent.status === "running" && runningStep(agent.parts)) || setupOf(agent) }}</span>
          <span v-if="agent.status === 'running'" class="state" role="img" aria-label="Working">
            <BrailleLoader rhythm="swim" />
          </span>
          <span v-else class="state" :class="agent.status">{{ agent.status === "failed" ? "Failed" : "Done" }}</span>
          <span class="time">{{ formatDuration(secondsOf([agent], now)) }}</span>
        </button>
        <IconButton
          v-if="agent.status === 'running'"
          small
          :icon="X"
          :label="`Stop “${agent.task}”`"
          @click="emit('stop', agent.id)"
        />
      </li>
    </ul>
  </details>
</template>

<style scoped>
.summary {
  display: flex;
  align-items: center;
  gap: var(--space-3);
  border-radius: var(--radius-medium);
  list-style: none;
}

.summary::-webkit-details-marker {
  display: none;
}

.faces {
  display: flex;
}

.face {
  display: grid;
  place-items: center;
  width: 28px;
  height: 28px;
  border-radius: 50%;
  background: var(--bg-raised);
  /* A ring in the color of the page separates the circles. */
  box-shadow: 0 0 0 2px var(--bg-panel);
  font-size: 11px;
}

.face + .face {
  margin-left: -4px;
}

.heading {
  display: grid;
  flex: 1;
  line-height: 1.35;
}

.title {
  font-size: var(--text-small);
  font-weight: 600;
}

.state {
  color: var(--text-secondary);
  font-size: 12px;
}

.state.failed {
  color: var(--text-danger);
}

.time,
.chevron {
  color: var(--text-secondary);
}

.time {
  font-size: var(--text-small);
  font-variant-numeric: tabular-nums;
}

.chevron {
  transition: transform var(--duration-fast) var(--ease-out);
}

.subagents[open] > .summary > .chevron {
  transform: rotate(180deg);
}

.list {
  margin: var(--space-2) 0 0;
  padding: 0;
  list-style: none;
}

.item {
  display: flex;
  align-items: center;
  margin-inline: calc(-1 * var(--space-2));
}

.agent {
  display: flex;
  flex: 1;
  align-items: center;
  gap: var(--space-3);
  min-width: 0;
  height: 30px;
  padding-inline: var(--space-2);
  border: 0;
  border-radius: var(--radius-small);
  background: none;
  color: inherit;
  font: inherit;
  font-size: var(--text-small);
  text-align: left;
  transition: background-color var(--duration-fast) var(--ease-out);
}

.agent:hover {
  background: var(--bg-hover);
}

.agent:active {
  transform: scale(0.99);
}

.logo {
  opacity: 0.8;
}

.task {
  flex: 0 1 auto;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.name {
  flex: 1 1 40%;
  min-width: 0;
  overflow: hidden;
  color: var(--text-tertiary);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.agent > .time {
  min-width: 48px;
  text-align: right;
}
</style>
