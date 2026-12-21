<script setup lang="ts">
import { computed } from "vue";
import { useSettingsStore } from "../../lib/settings";
import AgentLogo from "./AgentLogo.vue";
import { AGENTS } from "./agents";
import type { Agent } from "./agents/agent";
import { useAgentsStore } from "./agents/agents-store";
import ExternalLink from "./markdown/ExternalLink.vue";

/** Which agents work on this computer, and which one a new chat starts with. */
const agents = useAgentsStore();
const settings = useSettingsStore();
agents.loadListings();

function stateOf(agent: Agent): string {
  const listing = agents.listingOf(agent);
  switch (listing.type) {
    case "loading":
      return "Looking for it…";
    case "missing":
      return "Not installed.";
    case "signedOut":
      return `Not signed in. Run “${listing.command}” in a terminal.`;
    case "failed":
      return listing.message;
    case "ready": {
      const count = listing.models.length;
      const model = agents.newSetup(agent.id).model;
      return `Ready, with ${count} model${count === 1 ? "" : "s"}. New chats use ${model?.name ?? "its default model"}.`;
    }
  }
}

const rows = computed(() =>
  AGENTS.map((agent) => {
    const listing = agents.listingOf(agent);
    return {
      agent,
      state: stateOf(agent),
      isReady: listing.type === "ready",
      installUrl: listing.type === "missing" ? listing.installUrl : null,
    };
  }),
);
</script>

<template>
  <fieldset class="agents" aria-label="Agent for new chats">
    <label v-for="{ agent, state, isReady, installUrl } in rows" :key="agent.id" class="agent">
      <AgentLogo :agent="agent.id" :size="18" />
      <span class="text">
        <span class="name">{{ agent.name }}</span>
        <span class="state" :class="{ ready: isReady }">
          {{ state }}
          <ExternalLink v-if="installUrl" :href="installUrl">How to install it</ExternalLink>
        </span>
      </span>
      <span v-if="agent.id === agents.agentOf({ agent: settings.chatAgent }).id" class="chosen">New chats</span>
      <input
        class="input"
        type="radio"
        name="agent"
        :value="agent.id"
        :checked="agent.id === agents.agentOf({ agent: settings.chatAgent }).id"
        @change="agents.chooseDefault(agent)"
      />
    </label>
  </fieldset>
</template>

<style scoped>
.agents {
  display: grid;
  gap: 2px;
  min-width: 0;
  margin: 0 calc(-1 * var(--space-3));
  padding: 0;
  border: 0;
}

.agent {
  position: relative;
  display: flex;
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

/* Above the input, which covers the row. */
.state :deep(a) {
  position: relative;
  z-index: 1;
}
</style>
