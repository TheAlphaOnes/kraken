<script setup lang="ts">
import { computed, shallowRef, useTemplateRef } from "vue";
import { Trash2 } from "reicon-vue";
import { useSettingsStore } from "../../lib/settings";
import Button from "../../ui/Button.vue";
import ConfirmDialog from "../../ui/ConfirmDialog.vue";
import IconButton from "../../ui/IconButton.vue";
import AgentLogo from "./AgentLogo.vue";
import AgentNotReady from "./AgentNotReady.vue";
import type { Agent } from "./agents/agent";
import { useAgentsStore } from "./agents/agents-store";

/** Which agents work on this computer, and which one a new chat starts with. */
const emit = defineEmits<{ add: [] }>();

const agents = useAgentsStore();
const settings = useSettingsStore();
agents.loadListings();

const addButton = useTemplateRef("addButton");
const removing = shallowRef<Agent | null>(null);
const problem = shallowRef("");

const chosen = computed(() => agents.agentOf({ agent: settings.chatAgent }).id);
/** Those of the app that are not on this computer are offered on the page to add one. */
const rows = computed(() =>
  agents.all
    .map((agent) => ({ agent, listing: agents.listingOf(agent) }))
    .filter(({ agent, listing }) => agent.command || agent.id === chosen.value || listing.type !== "missing"),
);

function readyText(agent: Agent, count: number): string {
  if (count === 0) return "Ready. It chooses its own model.";
  const model = agents.newSetup(agent.id).model;
  return `Ready, with ${count} model${count === 1 ? "" : "s"}. New chats use ${model?.name ?? "its default model"}.`;
}

async function confirmRemoval() {
  const agent = removing.value;
  removing.value = null;
  if (!agent) return;
  try {
    await agents.remove(agent);
    problem.value = "";
  } catch (reason) {
    problem.value = String(reason);
  }
}

defineExpose({ focusAdd: () => (addButton.value?.$el as HTMLElement | undefined)?.focus() });
</script>

<template>
  <div class="settings">
    <fieldset class="list" aria-label="Agent for new chats">
      <div v-for="{ agent, listing } in rows" :key="agent.id" class="row">
        <label class="agent" :title="agent.command">
          <AgentLogo :agent="agent.id" :size="18" />
          <span class="text">
            <span class="name">{{ agent.name }}</span>
            <span class="state">
              <template v-if="listing.type === 'loading'">Looking for it…</template>
              <template v-else-if="listing.type === 'failed'">{{ listing.message }}</template>
              <template v-else-if="listing.type === 'ready'">{{ readyText(agent, listing.models.length) }}</template>
              <AgentNotReady v-else :agent="agent" :listing="listing" />
            </span>
          </span>
          <span v-if="agent.id === chosen" class="chosen">New chats</span>
          <input
            class="input"
            type="radio"
            name="agent"
            :value="agent.id"
            :checked="agent.id === chosen"
            @change="agents.chooseDefault(agent)"
          />
        </label>
        <IconButton
          v-if="agent.command"
          :icon="Trash2"
          :label="`Remove ${agent.name}`"
          small
          @click="removing = agent"
        />
      </div>
    </fieldset>
    <p v-if="problem || agents.addedError" class="problem" role="alert">{{ problem || agents.addedError }}</p>

    <Button ref="addButton" class="add" @click="emit('add')">Add an agent</Button>

    <ConfirmDialog
      v-if="removing"
      :title="`Remove ${removing.name}?`"
      confirm-label="Remove"
      @confirm="confirmRemoval"
      @cancel="removing = null"
    >
      Its chats stay, and go on with {{ agents.all[0].name }}. Its program stays on this computer.
    </ConfirmDialog>
  </div>
</template>

<style scoped>
.settings {
  display: grid;
  gap: var(--space-3);
  min-width: 0;
}

/* The rows reach out, so that their logos are on the line of the other settings. */
.list {
  display: grid;
  gap: 2px;
  min-width: 0;
  margin: 0 calc(-1 * var(--space-3));
  padding: 0;
  border: 0;
}

.row {
  display: flex;
  align-items: center;
  gap: var(--space-1);
}

.agent {
  position: relative;
  display: flex;
  flex: 1;
  align-items: center;
  gap: var(--space-3);
  min-height: 52px;
  padding: 6px var(--space-3);
  border-radius: var(--radius-medium);
  font-size: var(--text-small);
  transition: background-color var(--duration-fast) var(--ease-out);
}

.agent:hover {
  background: var(--bg-hover);
}

.agent:has(:focus-visible) {
  outline: 2px solid var(--focus-ring);
}

.text {
  display: grid;
  flex: 1;
  min-width: 0;
}

.name {
  font-weight: 600;
}

.state {
  color: var(--text-tertiary);
  font-size: 12px;
  overflow-wrap: anywhere;
}

.chosen {
  color: var(--accent);
  font-weight: 500;
}

.input {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  margin: 0;
  opacity: 0;
}

.add {
  justify-self: start;
  margin-bottom: var(--space-3);
}

.problem {
  margin: 0;
  color: var(--text-danger);
  font-size: 12px;
}
</style>
