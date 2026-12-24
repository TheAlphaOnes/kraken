<script setup lang="ts">
import { computed, shallowRef } from "vue";
import { Magnifier } from "reicon-vue";
import Button from "../../ui/Button.vue";
import ChoiceGroup from "../../ui/ChoiceGroup.vue";
import { useAgentsStore } from "./agents/agents-store";
import { agentApi, type RegistryAgent } from "./agents/api";
import ExternalLink from "./markdown/ExternalLink.vue";

/** Adds any agent that speaks the Agent Client Protocol. Rust asks the user before it is added. */
const WAYS = [
  { value: "list", label: "From the list" },
  { value: "command", label: "With a command" },
] as const;

const agents = useAgentsStore();
const way = shallowRef<(typeof WAYS)[number]["value"]>("list");
const problem = shallowRef("");
const isBusy = shallowRef(false);

const listed = shallowRef<RegistryAgent[] | null>(null);
const query = shallowRef("");
const found = computed(() => {
  const wanted = query.value.trim().toLowerCase();
  return listed.value?.filter(({ name, description }) => `${name} ${description}`.toLowerCase().includes(wanted));
});

const name = shallowRef("");
const program = shallowRef("");
const args = shallowRef("");
const variables = shallowRef("");

async function run(work: () => Promise<void>) {
  isBusy.value = true;
  problem.value = "";
  try {
    await work();
  } catch (reason) {
    problem.value = reason instanceof Error ? reason.message : String(reason);
  } finally {
    isBusy.value = false;
  }
}

const loadList = () =>
  run(async () => {
    listed.value = await agentApi.registry();
  });
void loadList();

const addListed = ({ id }: RegistryAgent) =>
  run(async () => {
    if (await agents.addListed(id)) listed.value = await agentApi.registry();
  });

const linesOf = (text: string) =>
  text
    .split("\n")
    .map((line) => line.trim())
    .filter(Boolean);

const addCustom = () =>
  run(async () => {
    const environment = linesOf(variables.value).map((line): [string, string] => {
      const end = line.indexOf("=");
      // Rust refuses a variable without a name.
      return end < 0 ? ["", ""] : [line.slice(0, end).trim(), line.slice(end + 1)];
    });
    const agent = { name: name.value, program: program.value, args: linesOf(args.value), environment };
    if (!(await agents.add(agent))) return;
    for (const field of [name, program, args, variables]) field.value = "";
  });
</script>

<template>
  <section class="add" aria-label="Add an agent">
    <ChoiceGroup v-model="way" class="ways" :options="WAYS" label="How to add it" />

    <template v-if="way === 'list'">
      <label class="search">
        <Magnifier :size="14" aria-hidden="true" />
        <input
          v-model="query"
          class="search-field"
          type="text"
          placeholder="Search"
          aria-label="Search agents"
          autocomplete="off"
          spellcheck="false"
          @keydown.esc="query = ''"
        />
      </label>
      <ul v-if="found && found.length > 0" class="list">
        <li v-for="agent in found" :key="agent.id" class="item">
          <span class="text">
            <span class="name">{{ agent.name }}</span>
            <span class="description">
              {{ agent.description }}
              <ExternalLink v-if="agent.website" :href="agent.website">
                {{ agent.needsInstall ? "Install it first" : "Website" }}
              </ExternalLink>
            </span>
          </span>
          <Button v-if="agent.hasUpdate" :disabled="isBusy" @click="addListed(agent)">Update</Button>
          <span v-else-if="agent.isAdded" class="description">Added</span>
          <Button v-else :disabled="isBusy" :aria-label="`Add ${agent.name}`" @click="addListed(agent)">Add</Button>
        </li>
      </ul>
      <p v-else-if="found" class="note">No agent matches “{{ query.trim() }}”.</p>
      <p v-else-if="isBusy" class="note" role="status">Loading…</p>
      <Button v-else class="submit" @click="loadList">Try again</Button>
    </template>

    <form v-else class="form" @submit.prevent="addCustom">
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
        <textarea v-model="variables" class="code" rows="2" autocomplete="off" spellcheck="false" />
      </label>
      <p class="note">The program must speak the Agent Client Protocol (ACP) over its input and output.</p>
      <input type="submit" class="hidden" />
      <Button class="submit" :disabled="isBusy" @click="addCustom">Add agent</Button>
    </form>
    <p v-if="problem" class="problem" role="alert">{{ problem }}</p>
  </section>
</template>

<style scoped>
.add {
  display: grid;
  gap: var(--space-3);
  min-width: 0;
  font-size: var(--text-small);
}

.ways,
.submit {
  justify-self: start;
}

.search {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  height: var(--control-size);
  color: var(--text-tertiary);
}

.search-field {
  flex: 1;
  min-width: 0;
  padding: 0;
  border: 0;
  outline: none;
  background: none;
  color: var(--text-primary);
  font: inherit;
}

.search-field::placeholder {
  color: var(--text-tertiary);
}

.list {
  max-height: 360px;
  margin: 0;
  padding: 0;
  overflow-y: auto;
  overscroll-behavior: contain;
  list-style: none;
}

.item {
  display: flex;
  align-items: center;
  gap: var(--space-4);
  min-height: 52px;
  padding-block: 6px;
}

.text {
  display: grid;
  flex: 1;
  min-width: 0;
}

.name {
  font-weight: 600;
}

.description {
  color: var(--text-tertiary);
  font-size: 12px;
}

.form {
  display: grid;
  gap: var(--space-3);
}

.field {
  display: grid;
  gap: var(--space-1);
  color: var(--text-secondary);
}

.field :is(input, textarea) {
  min-width: 0;
  padding: 6px var(--space-2);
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

/* Lets Enter in a field add the agent. */
.hidden {
  display: none;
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
