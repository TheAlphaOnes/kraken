<script setup lang="ts">
import { computed, nextTick, useTemplateRef } from "vue";
import { Add } from "reicon-vue";
import AgentLogo from "../AgentLogo.vue";
import type { Agent, Model } from "../agents/agent";
import { useAgentsStore, type Setup } from "../agents/agents-store";
import ComposerDrawer from "./ComposerDrawer.vue";
import ModelList from "./ModelList.vue";
import PickerButton from "./PickerButton.vue";
import { usePopup } from "../../../ui/use-popup";

const { setup } = defineProps<{ setup: Setup }>();
const emit = defineEmits<{ close: []; change: [setup: Setup] }>();

const agents = useAgentsStore();

const root = useTemplateRef<HTMLElement>("root");
const list = useTemplateRef<InstanceType<typeof ModelList>>("list");

const { isOpen, open, leave, handleFocusOut } = usePopup(root, () => emit("close"));

const agent = computed(() => agents.agentOf(setup));
const label = computed(() => [agent.value.name, setup.model?.name].filter(Boolean).join(", "));
/** With the agent of this chat, also when the user took it out of the list. */
const choices = computed(() => (agents.kept.includes(agent.value) ? agents.kept : [...agents.kept, agent.value]));
const agentIndex = computed(() => choices.value.indexOf(agent.value));

/** The second line of an agent. */
function summaryOf(other: Agent): string {
  const { type } = agents.listingOf(other);
  if (type === "missing") return "Not installed";
  if (type === "signedOut") return "Not signed in";
  const model = other === agent.value ? setup.model : agents.newSetup(other.id).model;
  return model?.name ?? "Default model";
}

async function show() {
  open();
  agents.loadListings(choices.value);
  await nextTick();
  list.value?.focus();
}

function chooseAgent(other: Agent) {
  if (other !== agent.value) emit("change", agents.withAgent(other));
  list.value?.focus();
}

function stepAgent(step: number) {
  const { length } = choices.value;
  chooseAgent(choices.value[(agentIndex.value + step + length) % length]);
}

function choose(owner: Agent, model: Model) {
  emit("change", agents.withModel(setup, owner, model));
  leave();
}
defineExpose({ show });
</script>

<template>
  <div ref="root" class="picker" @focusout="handleFocusOut" @keydown.esc.prevent="leave">
    <PickerButton
      :label="`Agent and model: ${label}`"
      :is-open="isOpen"
      aria-haspopup="dialog"
      @click="isOpen ? leave() : show()"
    >
      <AgentLogo :agent="agent.id" :size="14" />
      <span class="current">{{ setup.model?.name ?? agent.name }}</span>
    </PickerButton>

    <ComposerDrawer :open="isOpen" role="dialog" aria-label="Agent and model">
      <div class="panes">
        <div class="agents" role="group" aria-label="Agents">
          <span class="marker" :style="{ '--index': agentIndex }" aria-hidden="true" />
          <button
            v-for="other in choices"
            :key="other.id"
            type="button"
            class="agent"
            :aria-pressed="other === agent"
            :aria-label="`${other.name}, ${summaryOf(other)}`"
            :title="other.name"
            @click="chooseAgent(other)"
          >
            <AgentLogo :agent="other.id" :size="18" />
            <span class="names">
              <span class="agent-name">{{ other.name }}</span>
              <span class="summary">{{ summaryOf(other) }}</span>
            </span>
          </button>
          <button
            type="button"
            class="add"
            aria-label="Add an agent"
            title="Add an agent"
            @click="agents.isAdding = true"
          >
            <span class="add-icon"><Add :size="14" aria-hidden="true" /></span>
            <span class="add-label">Add an agent</span>
          </button>
        </div>
        <ModelList ref="list" class="models" :agent="agent" :setup="setup" @choose="choose" @step-agent="stepAgent" />
      </div>
    </ComposerDrawer>
  </div>
</template>

<style scoped>
/* Not positioned, so the drawer is as wide as the message box. */
.picker {
  min-width: 0;
}

.current,
.agent-name,
.summary {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.panes {
  display: grid;
  grid-template-rows: minmax(0, 1fr);
  grid-template-columns: minmax(130px, 190px) minmax(0, 1fr);
  height: 320px;
}

.agents {
  --row: 52px;

  position: relative;
  padding: var(--space-2);
  overflow-y: auto;
}

/* Slides to the chosen agent. */
.marker {
  position: absolute;
  inset: var(--space-2) var(--space-2) auto;
  height: var(--row);
  border-radius: var(--radius-medium);
  background: var(--bg-selected);
  transform: translateY(calc(var(--index) * var(--row)));
  transition: transform var(--duration-fast) var(--ease-out);
}

.agent,
.add {
  position: relative;
  display: flex;
  align-items: center;
  gap: 10px;
  width: 100%;
  height: var(--row);
  padding-inline: var(--space-3);
  border: 0;
  border-radius: var(--radius-medium);
  background: none;
  color: var(--text-secondary);
  font-size: var(--text-small);
  line-height: 18px;
  text-align: left;
  transition: color var(--duration-fast) var(--ease-out);
}

.add {
  height: 36px;
  color: var(--text-tertiary);
}

/* As wide as a logo, so that the words are on one line. */
.add-icon {
  display: grid;
  flex: none;
  place-items: center;
  width: 18px;
}

.add:hover,
.agent:hover,
.agent[aria-pressed="true"] {
  color: var(--text-primary);
}

.names {
  display: grid;
  min-width: 0;
}

.agent-name {
  font-weight: 600;
}

.summary {
  color: var(--text-tertiary);
  font-size: 12px;
}

.models {
  border-left: 1px solid var(--border-default);
}

/* In the sidebar, the logos have to do, so that the names of the models have the room. */
@container center (max-width: 420px) {
  .panes {
    grid-template-columns: auto minmax(0, 1fr);
  }

  .agents {
    --row: 40px;

    scrollbar-width: none;
  }

  .agent,
  .add {
    justify-content: center;
    width: 40px;
    padding-inline: 0;
  }

  .names,
  .add-label {
    display: none;
  }
}
</style>
