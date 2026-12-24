<script setup lang="ts">
import { computed, nextTick, onMounted, reactive, shallowRef, useTemplateRef } from "vue";
import { Add, MinusCircle } from "reicon-vue";
import Button from "../../ui/Button.vue";
import IconButton from "../../ui/IconButton.vue";
import AgentLogo from "./AgentLogo.vue";
import { useAgentsStore } from "./agents/agents-store";
import { nameOf, readCommandLine } from "./agents/command-line";

/** Adds an agent that is not in the public list. */
const emit = defineEmits<{ added: []; cancel: [] }>();

const agents = useAgentsStore();
const form = useTemplateRef<HTMLElement>("form");
const problem = shallowRef("");
const isBusy = shallowRef(false);

const command = shallowRef("");
/** Null until the user writes one, so that it follows the command. */
const ownName = shallowRef<string | null>(null);
const variables = reactive<{ id: number; name: string; value: string }[]>([]);
let lastId = 0;

const line = computed(() => {
  try {
    return readCommandLine(command.value);
  } catch {
    return null; // Told when the user adds the agent, not while they still write.
  }
});
const name = computed(() => ownName.value ?? (line.value ? nameOf(line.value) : ""));

async function focusField(selector: string) {
  await nextTick();
  form.value?.querySelector<HTMLInputElement>(selector)?.focus();
}

function addVariable() {
  variables.push({ id: ++lastId, name: "", value: "" });
  void focusField(".variable:last-of-type input");
}

function removeVariable(id: number) {
  variables.splice(
    variables.findIndex((variable) => variable.id === id),
    1,
  );
  void focusField(".add-variable");
}

async function add() {
  if (isBusy.value) return;
  isBusy.value = true;
  problem.value = "";
  try {
    const { program, args, environment } = readCommandLine(command.value);
    // An empty row is not a variable. Rust refuses one without a name.
    const written = variables.filter((variable) => variable.name.trim() || variable.value);
    const added = await agents.add({
      name: name.value.trim(),
      program,
      args,
      environment: [...environment, ...written.map((known): [string, string] => [known.name.trim(), known.value])],
    });
    if (added) emit("added");
  } catch (reason) {
    problem.value = reason instanceof Error ? reason.message : String(reason);
  } finally {
    isBusy.value = false;
  }
}

onMounted(() => focusField("#agent-command"));
</script>

<template>
  <form ref="form" class="form" @submit.prevent="add">
    <section class="section">
      <div class="about">
        <label class="title" for="agent-command">Command</label>
        <p class="note">Any program that speaks the Agent Client Protocol (ACP).</p>
      </div>
      <input
        id="agent-command"
        v-model="command"
        class="field code"
        type="text"
        placeholder="npx -y my-agent --acp"
        autocomplete="off"
        autocapitalize="off"
        spellcheck="false"
      />
    </section>

    <section class="section">
      <div class="about">
        <label class="title" for="agent-name">Name</label>
        <p class="note">How it shows in your list of agents.</p>
      </div>
      <span class="field named">
        <AgentLogo agent="" :size="16" />
        <input
          id="agent-name"
          class="bare"
          type="text"
          :value="name"
          maxlength="60"
          placeholder="My agent"
          autocomplete="off"
          spellcheck="false"
          @input="ownName = ($event.target as HTMLInputElement).value || null"
        />
      </span>
    </section>

    <section class="section">
      <div class="about">
        <h2 class="title">Variables</h2>
        <p class="note">Such as an API key. They stay on this computer.</p>
      </div>
      <div class="variables">
        <div v-for="variable in variables" :key="variable.id" class="variable">
          <input
            v-model="variable.name"
            class="field code"
            type="text"
            placeholder="NAME"
            aria-label="Name of the variable"
            autocomplete="off"
            autocapitalize="off"
            spellcheck="false"
          />
          <input
            v-model="variable.value"
            class="field code"
            type="password"
            placeholder="Value"
            :aria-label="`Value of ${variable.name || 'the variable'}`"
            autocomplete="off"
          />
          <IconButton small :icon="MinusCircle" label="Remove variable" @click="removeVariable(variable.id)" />
        </div>
        <button type="button" class="add-variable" @click="addVariable">
          <Add :size="14" aria-hidden="true" /> Add a variable
        </button>
      </div>
    </section>

    <footer class="footer">
      <p v-if="problem" class="problem" role="alert">{{ problem }}</p>
      <!-- Lets Enter in a field add the agent. -->
      <input type="submit" class="hidden" />
      <Button @click="emit('cancel')">Cancel</Button>
      <Button variant="primary" :disabled="isBusy || !line?.program || !name.trim()" @click="add">Add agent</Button>
    </footer>
  </form>
</template>

<style scoped>
/* The names on the left and the fields on the right, as in the settings. */
.section {
  display: grid;
  grid-template-columns: 240px minmax(0, 1fr);
  gap: var(--space-6);
  padding-block: var(--space-6);
  border-top: 1px solid var(--border-default);
}

.title {
  display: block;
  margin: 0;
  font-size: var(--text-small);
  font-weight: 600;
}

.note {
  margin: 2px 0 0;
  color: var(--text-tertiary);
  font-size: 12px;
}

.field {
  align-self: start;
  width: 100%;
  min-width: 0;
  height: 36px;
  padding: 0 var(--space-3);
  border: 1px solid var(--border-default);
  border-radius: var(--radius-medium);
  outline: none;
  background: var(--bg-root);
  color: var(--text-primary);
  font: inherit;
  transition: border-color var(--duration-fast) var(--ease-out);
}

.field:hover {
  border-color: var(--border-strong);
}

/* The border itself shows the focus, without a second frame around it. */
.field:is(:focus, :focus-within) {
  border-color: var(--focus-ring);
}

.code {
  font: 12px var(--font-mono);
}

:is(.field, .bare)::placeholder {
  color: var(--text-tertiary);
}

.named {
  display: flex;
  align-items: center;
  gap: var(--space-2);
}

.bare {
  flex: 1;
  min-width: 0;
  padding: 0;
  border: 0;
  outline: none;
  background: none;
  color: inherit;
  font: inherit;
}

.variables {
  display: grid;
  gap: var(--space-2);
  justify-items: start;
}

.variable {
  display: grid;
  grid-template-columns: 2fr 3fr auto;
  align-items: center;
  gap: var(--space-2);
  width: 100%;
}

.add-variable {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  height: 36px;
  padding: 0;
  border: 0;
  border-radius: var(--radius-small);
  background: none;
  color: var(--text-secondary);
  transition: color var(--duration-fast) var(--ease-out);
}

.add-variable:hover {
  color: var(--text-primary);
}

.footer {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: var(--space-2);
  padding-top: var(--space-6);
  border-top: 1px solid var(--border-default);
}

.problem {
  flex: 1;
  margin: 0;
  color: var(--text-danger);
  font-size: 12px;
}

.hidden {
  display: none;
}

@container add-agent (max-width: 600px) {
  .section {
    grid-template-columns: minmax(0, 1fr);
    gap: var(--space-3);
  }
}
</style>
