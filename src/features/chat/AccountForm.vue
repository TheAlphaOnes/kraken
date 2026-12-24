<script setup lang="ts">
import { onMounted, shallowRef, useTemplateRef } from "vue";
import Button from "../../ui/Button.vue";
import ChoiceGroup from "../../ui/ChoiceGroup.vue";
import AgentLogo from "./AgentLogo.vue";
import { useAgentsStore } from "./agents/agents-store";

/** Another account of the user, in a row that looks like those of the agents. */
const emit = defineEmits<{ added: []; cancel: [] }>();

/** Those that keep the login of each folder apart, see `accounts.rs`. */
const AGENTS = [
  { value: "claude", label: "Claude" },
  { value: "codex", label: "Codex" },
] as const;

const agents = useAgentsStore();
const field = useTemplateRef<HTMLInputElement>("field");
const agent = shallowRef<(typeof AGENTS)[number]["value"]>("claude");
const name = shallowRef("");
const problem = shallowRef("");
const isBusy = shallowRef(false);

async function add() {
  if (isBusy.value || !name.value.trim()) return;
  isBusy.value = true;
  try {
    await agents.addAccount(agent.value, name.value.trim());
    emit("added");
  } catch (reason) {
    problem.value = reason instanceof Error ? reason.message : String(reason);
  } finally {
    isBusy.value = false;
  }
}

onMounted(() => field.value?.focus());
</script>

<template>
  <form class="form" @submit.prevent="add" @keydown.esc.stop="emit('cancel')">
    <div class="row">
      <AgentLogo :agent="agent" :size="18" />
      <input
        ref="field"
        v-model="name"
        class="name"
        type="text"
        placeholder="Name, such as Work"
        aria-label="Name of the account"
        maxlength="30"
        autocomplete="off"
        spellcheck="false"
      />
      <ChoiceGroup v-model="agent" :options="AGENTS" label="Agent" />
    </div>
    <p v-if="problem" class="note problem" role="alert">{{ problem }}</p>
    <p class="note">
      For another account of your own. It has its own sign-in, settings and history. You choose it in the model picker,
      and KrakenCode never changes the account by itself.
    </p>
    <div class="buttons">
      <!-- Lets Enter in the field add the account. -->
      <input type="submit" class="hidden" />
      <Button @click="emit('cancel')">Cancel</Button>
      <Button variant="primary" :disabled="isBusy || !name.trim()" @click="add">Add account</Button>
    </div>
  </form>
</template>

<style scoped>
.form {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: var(--space-2);
}

.buttons {
  display: flex;
  gap: var(--space-2);
  padding-top: var(--space-1);
}

.row {
  display: flex;
  align-items: center;
  gap: var(--space-3);
  min-height: 52px;
  margin-inline: calc(-1 * var(--space-3));
  padding: 6px var(--space-3);
  border-radius: var(--radius-medium);
  background: var(--bg-hover);
}

.name {
  flex: 1;
  min-width: 0;
  padding: 0;
  border: 0;
  outline: none;
  background: none;
  color: var(--text-primary);
  font: inherit;
  font-size: var(--text-small);
  font-weight: 600;
}

.name::placeholder {
  color: var(--text-tertiary);
  font-weight: 400;
}

.hidden {
  display: none;
}

.note {
  margin: 0;
  color: var(--text-tertiary);
  font-size: 12px;
}

.problem {
  color: var(--text-danger);
}
</style>
