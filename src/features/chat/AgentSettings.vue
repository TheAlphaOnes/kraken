<script setup lang="ts">
import { computed, nextTick, shallowRef, useTemplateRef } from "vue";
import { MinusCircle } from "reicon-vue";
import Button from "../../ui/Button.vue";
import ConfirmDialog from "../../ui/ConfirmDialog.vue";
import IconButton from "../../ui/IconButton.vue";
import AccountForm from "./AccountForm.vue";
import AgentLogo from "./AgentLogo.vue";
import AgentNotReady from "./AgentNotReady.vue";
import type { Agent } from "./agents/agent";
import { useAgentsStore } from "./agents/agents-store";

/** Which agents work on this computer, and which one a new chat starts with. */
const emit = defineEmits<{ add: [] }>();

const agents = useAgentsStore();
agents.loadListings();

const addButton = useTemplateRef("addButton");
const removing = shallowRef<Agent | null>(null);
const problem = shallowRef("");
const isAddingAccount = shallowRef(false);
const accountButton = useTemplateRef("accountButton");

async function closeAccountForm() {
  isAddingAccount.value = false;
  await nextTick();
  (accountButton.value?.$el as HTMLElement | undefined)?.focus();
}

const chosen = computed(() => agents.preferred.id);
const rows = computed(() => agents.kept.map((agent) => ({ agent, listing: agents.listingOf(agent) })));

function readyText(agent: Agent, count: number): string {
  if (count === 0) return "Ready. It chooses its own model.";
  const model = agents.newSetup(agent.id).model;
  return `Ready, with ${count} model${count === 1 ? "" : "s"}. New chats use ${model?.name ?? "its default model"}.`;
}

/** One of the app is only hidden. */
function askToRemove(agent: Agent) {
  if (agent.command || agent.accountOf) removing.value = agent;
  else void remove(agent);
}

async function remove(agent: Agent) {
  removing.value = null;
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
          v-if="rows.length > 1"
          :icon="MinusCircle"
          :label="`Remove ${agent.name}`"
          small
          @click="askToRemove(agent)"
        />
      </div>
    </fieldset>
    <p v-if="problem || agents.addedError" class="problem" role="alert">{{ problem || agents.addedError }}</p>

    <AccountForm v-if="isAddingAccount" class="account" @added="closeAccountForm" @cancel="closeAccountForm" />
    <div v-else class="add">
      <Button ref="addButton" @click="emit('add')">Add an agent</Button>
      <Button ref="accountButton" @click="isAddingAccount = true">Add an account</Button>
    </div>

    <ConfirmDialog
      v-if="removing"
      :title="`Remove ${removing.name}?`"
      confirm-label="Remove"
      is-danger
      @confirm="remove(removing)"
      @cancel="removing = null"
    >
      <template v-if="removing.accountOf">
        This signs out of it, and moves its settings and history to the Trash. Its chats stay, and go on with the agent
        for new chats.
      </template>
      <template v-else>
        Its chats stay, and go on with the agent for new chats. Its program stays on this computer.
      </template>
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
  color: var(--accent-text);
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
  display: flex;
  gap: var(--space-2);
}

.add,
.account {
  margin-bottom: var(--space-3);
}

.problem {
  margin: 0;
  color: var(--text-danger);
  font-size: 12px;
}
</style>
