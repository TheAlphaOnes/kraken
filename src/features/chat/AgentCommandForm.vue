<script setup lang="ts">
import { shallowRef } from "vue";
import Button from "../../ui/Button.vue";
import { useAgentsStore } from "./agents/agents-store";

/** Adds an agent that is not in the public list. */
const emit = defineEmits<{ added: [] }>();

const agents = useAgentsStore();
const problem = shallowRef("");
const isBusy = shallowRef(false);

const name = shallowRef("");
const program = shallowRef("");
const args = shallowRef("");
const variables = shallowRef("");

const linesOf = (text: string) =>
  text
    .split("\n")
    .map((line) => line.trim())
    .filter(Boolean);

async function add() {
  isBusy.value = true;
  problem.value = "";
  try {
    const environment = linesOf(variables.value).map((line): [string, string] => {
      const end = line.indexOf("=");
      // Rust refuses a variable without a name.
      return end < 0 ? ["", ""] : [line.slice(0, end).trim(), line.slice(end + 1)];
    });
    const agent = { name: name.value, program: program.value, args: linesOf(args.value), environment };
    if (await agents.add(agent)) emit("added");
  } catch (reason) {
    problem.value = reason instanceof Error ? reason.message : String(reason);
  } finally {
    isBusy.value = false;
  }
}
</script>

<template>
  <form class="form" @submit.prevent="add">
    <p class="note">The program must speak the Agent Client Protocol (ACP) over its input and output.</p>
    <label class="field">
      <span>Name</span>
      <input v-model="name" type="text" maxlength="60" autocomplete="off" required />
    </label>
    <label class="field">
      <span>Program</span>
      <input v-model="program" class="code" type="text" autocomplete="off" spellcheck="false" required />
    </label>
    <label class="field">
      <span>Arguments, one on each line</span>
      <textarea v-model="args" class="code" rows="3" autocomplete="off" spellcheck="false" />
    </label>
    <label class="field">
      <span>Variables, as NAME=value, one on each line</span>
      <textarea v-model="variables" class="code" rows="3" autocomplete="off" spellcheck="false" />
    </label>
    <p v-if="problem" class="problem" role="alert">{{ problem }}</p>
    <!-- Lets Enter in a field add the agent. -->
    <input type="submit" class="hidden" />
    <Button class="submit" variant="primary" :disabled="isBusy" @click="add">Add agent</Button>
  </form>
</template>

<style scoped>
.form {
  display: grid;
  gap: var(--space-4);
  max-width: 480px;
}

.field {
  display: grid;
  gap: 6px;
  color: var(--text-secondary);
}

.field :is(input, textarea) {
  min-width: 0;
  min-height: 36px;
  padding: var(--space-2) var(--space-3);
  border: 0;
  border-radius: var(--radius-medium);
  background: var(--bg-hover);
  color: var(--text-primary);
  font: inherit;
  resize: vertical;
}

.field .code {
  font: 12px / 1.6 var(--font-mono);
}

.hidden {
  display: none;
}

.submit {
  justify-self: start;
}

.note,
.problem {
  margin: 0;
  color: var(--text-tertiary);
  font-size: 12px;
}

.problem {
  color: var(--text-danger);
}
</style>
