<script setup lang="ts">
import { shallowRef } from "vue";
import Button from "../../ui/Button.vue";
import type { Agent } from "./agents/agent";
import { useAgentsStore, type Listing } from "./agents/agents-store";
import ExternalLink from "./markdown/ExternalLink.vue";

/** What the user has to do before an agent can work. */
const { agent, listing } = defineProps<{
  agent: Agent;
  listing: Extract<Listing, { type: "missing" | "signedOut" }>;
}>();

const agents = useAgentsStore();
const isSigningIn = shallowRef(false);
const problem = shallowRef("");

async function signIn(method: string) {
  isSigningIn.value = true;
  problem.value = "";
  try {
    await agents.signIn(agent, method);
  } catch (reason) {
    problem.value = reason instanceof Error ? reason.message : String(reason);
  } finally {
    isSigningIn.value = false;
  }
}
</script>

<template>
  <span v-if="listing.type === 'missing'">
    {{ agent.name }} is not installed.
    <ExternalLink v-if="listing.installUrl" class="link" :href="listing.installUrl">How to install it</ExternalLink>
  </span>
  <span v-else class="signed-out">
    <span>
      {{ agent.name }} is not signed in.
      <template v-if="listing.command">
        Run <code class="command">{{ listing.command }}</code> in a terminal, then open this again.
      </template>
    </span>
    <span v-if="isSigningIn" role="status">Sign in with the page that opens in your browser.</span>
    <span v-else-if="listing.methods.length > 0" class="methods">
      <Button v-for="{ id, name } in listing.methods" :key="id" @click.prevent="signIn(id)">{{ name }}</Button>
    </span>
    <span v-if="problem" class="problem" role="alert">{{ problem }}</span>
  </span>
</template>

<style scoped>
.signed-out {
  display: grid;
  gap: var(--space-2);
}

.command {
  color: var(--text-primary);
  font: 12px var(--font-mono);
  overflow-wrap: anywhere;
  user-select: text;
}

.methods {
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-2);
}

/* In the settings, an input covers the row. */
.link,
.methods,
.command {
  position: relative;
  z-index: 1;
}

.problem {
  color: var(--text-danger);
}
</style>
