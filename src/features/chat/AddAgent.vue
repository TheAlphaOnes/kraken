<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, shallowRef, useTemplateRef } from "vue";
import { ArrowLeft, ArrowUpRight, Check, Magnifier } from "reicon-vue";
import Button from "../../ui/Button.vue";
import IconButton from "../../ui/IconButton.vue";
import { useTerminalsStore } from "../terminal/terminals-store";
import AgentLogo from "./AgentLogo.vue";
import AgentCommandForm from "./AgentCommandForm.vue";
import type { Agent } from "./agents/agent";
import { useAgentsStore } from "./agents/agents-store";
import { agentApi, type RegistryAgent } from "./agents/api";
import ExternalLink from "../../ui/markdown/ExternalLink.vue";

/** A page of its own, to add any agent that speaks the Agent Client Protocol. */
const emit = defineEmits<{ close: [] }>();

const agents = useAgentsStore();
const terminals = useTerminalsStore();
const back = useTemplateRef("back");
const usesCommand = shallowRef(false);
const problem = shallowRef("");
const isLoading = shallowRef(false);
/** The id of the agent that is being added. */
const adding = shallowRef<string | null>(null);

const listed = shallowRef<RegistryAgent[] | null>(null);
const icons = shallowRef<Record<string, string>>({});
const query = shallowRef("");

const textOf = (reason: unknown) => (reason instanceof Error ? reason.message : String(reason));

async function loadList() {
  if (isLoading.value) return;
  isLoading.value = true;
  try {
    listed.value = await agentApi.registry();
    problem.value = "";
  } catch (reason) {
    problem.value = textOf(reason);
  } finally {
    isLoading.value = false;
  }
}

/** The list also works without the logos. */
async function loadIcons() {
  try {
    icons.value = await agentApi.keptIcons();
    icons.value = await agentApi.registryIcons();
  } catch (reason) {
    console.error("Could not load the logos of the agents.", reason);
  }
}

/** It is in the list at once, and works as soon as the program is there. */
function install({ agent, installCommand }: Item) {
  if (agent) agents.keep(agent);
  if (installCommand) terminals.request(installCommand);
}

async function add({ id, agent }: Item) {
  if (agent) return agents.keep(agent);
  adding.value = id;
  problem.value = "";
  try {
    // Rust asks the user, and shows what it runs.
    if (await agents.addListed(id)) await loadList();
  } catch (reason) {
    problem.value = textOf(reason);
  } finally {
    adding.value = null;
  }
}

interface Item {
  id: string;
  name: string;
  description: string;
  website: string | null;
  needsInstall: boolean;
  isAdded: boolean;
  hasUpdate: boolean;
  /** Only for one of the app. */
  agent?: Agent;
  installCommand?: string | null;
}

/** Those of the app. Asking a missing one takes no time, so one that still loads is there. */
const own = computed(() =>
  agents.all
    .filter(({ command, accountOf }) => !command && !accountOf)
    .map((agent): Item => {
      const listing = agents.listingOf(agent);
      const isMissing = listing.type === "missing";
      return {
        id: agent.id,
        name: agent.name,
        description: isMissing ? "Not on this computer" : "On this computer",
        website: isMissing ? listing.installUrl : null,
        needsInstall: isMissing,
        installCommand: isMissing ? listing.installCommand : null,
        // One without its program can be in the list, and still needs the button.
        isAdded: !isMissing && agents.kept.includes(agent),
        hasUpdate: false,
        agent,
      };
    }),
);

const groups = computed(() => {
  const wanted = query.value.trim().toLowerCase();
  const all: Item[] = [...own.value, ...(listed.value ?? [])].filter(({ name, description }) =>
    `${name} ${description}`.toLowerCase().includes(wanted),
  );
  return [
    { title: "Your agents", note: "", isThere: true, items: all.filter((item) => item.isAdded) },
    { title: "Ready to add", note: "", items: all.filter((item) => !item.needsInstall && !item.isAdded) },
    {
      title: "Install first",
      note: "An installer opens in a terminal. Press Enter there to run it.",
      items: all.filter((item) => item.needsInstall && !item.isAdded),
    },
  ].filter(({ items }) => items.length > 0);
});

function goBack() {
  if (usesCommand.value) usesCommand.value = false;
  else emit("close");
}

/** An agent may have been installed meanwhile. */
function lookAgain() {
  agents.loadListings(agents.all);
  void loadList();
}

agents.loadListings(agents.all);
void loadList();
void loadIcons();
onMounted(() => {
  (back.value?.$el as HTMLElement | undefined)?.focus({ preventScroll: true });
  window.addEventListener("focus", lookAgain);
});
onBeforeUnmount(() => window.removeEventListener("focus", lookAgain));
</script>

<template>
  <section class="scroll" data-glide="center" aria-labelledby="add-agent-title" @keydown.esc="goBack">
    <div class="page">
      <header class="header">
        <IconButton ref="back" class="back" :icon="ArrowLeft" label="Back" @click="goBack" />
        <h1 id="add-agent-title" class="heading">{{ usesCommand ? "Add with a command" : "Add an agent" }}</h1>
        <Button v-if="!usesCommand" @click="usesCommand = true">Use a command</Button>
      </header>

      <AgentCommandForm v-if="usesCommand" @added="emit('close')" @cancel="usesCommand = false" />
      <template v-else>
        <label class="search">
          <Magnifier :size="16" aria-hidden="true" />
          <input
            v-model="query"
            class="search-field"
            type="text"
            placeholder="Search agents"
            aria-label="Search agents"
            autocomplete="off"
            spellcheck="false"
            @keydown.esc.stop="query ? (query = '') : goBack()"
          />
        </label>

        <p v-if="problem" class="problem" role="alert">
          {{ problem }}
          <Button v-if="!listed" @click="loadList">Try again</Button>
        </p>

        <section v-for="group in groups" :key="group.title" class="group">
          <h2 class="group-title">{{ group.title }}</h2>
          <p v-if="group.note" class="note">{{ group.note }}</p>
          <ul class="grid" :class="{ there: group.isThere }">
            <li v-for="item in group.items" :key="item.id" class="item">
              <AgentLogo class="item-logo" :agent="item.id" :icon="icons[item.id]" :size="24" />
              <span class="text">
                <span class="name">
                  <ExternalLink v-if="item.website" class="website" :href="item.website">{{ item.name }}</ExternalLink>
                  <template v-else>{{ item.name }}</template>
                </span>
                <span class="description" :title="item.description">{{ item.description }}</span>
              </span>
              <span v-if="item.isAdded && !item.hasUpdate" class="added"
                ><Check :size="12" aria-hidden="true" />Added</span
              >
              <button
                v-else-if="item.isAdded || !item.needsInstall"
                type="button"
                class="action"
                :disabled="adding !== null"
                :aria-label="`${item.hasUpdate ? 'Update' : 'Add'} ${item.name}`"
                @click="add(item)"
              >
                {{ adding === item.id ? "Adding…" : item.hasUpdate ? "Update" : "Add" }}
              </button>
              <button
                v-else-if="item.installCommand"
                type="button"
                class="action"
                :aria-label="`Install ${item.name}`"
                :title="item.installCommand"
                @click="install(item)"
              >
                Install
              </button>
              <ExternalLink v-else-if="item.website" class="action" :href="item.website">
                Website <ArrowUpRight :size="12" aria-hidden="true" />
              </ExternalLink>
            </li>
          </ul>
        </section>

        <p v-if="!listed && isLoading" class="note" role="status">Loading the list…</p>
        <p v-else-if="listed && groups.length === 0" class="note">
          No agent matches “{{ query.trim() }}”. One that is not listed can be added with a command.
        </p>
      </template>
    </div>
  </section>
</template>

<style scoped>
.scroll {
  height: 100%;
  container: add-agent / inline-size;
  overflow-y: auto;
}

.page {
  max-width: 840px;
  margin-inline: auto;
  padding: var(--space-6) var(--space-6) calc(var(--bottom-bar-clearance) + var(--space-4));
  font-size: var(--text-small);
}

.header {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  min-height: var(--control-size);
  padding-bottom: var(--space-6);
}

/* Puts the arrow, not its hover background, on the line of the page. */
.back {
  margin-left: -7px;
}

.heading {
  flex: 1;
  margin: 0;
  font-size: 20px;
  font-weight: 600;
  letter-spacing: -0.02em;
}

.search {
  display: flex;
  align-items: center;
  gap: var(--space-3);
  height: 40px;
  padding-inline: var(--space-3);
  border-radius: var(--radius-medium);
  background: var(--bg-hover);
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

.group {
  padding-top: calc(var(--space-6) + var(--space-2));
}

.group-title {
  margin: 0;
  font-size: var(--text-small);
  font-weight: 600;
}

.grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: var(--space-1) var(--space-6);
  margin: var(--space-2) calc(-1 * var(--space-3)) 0;
  padding: 0;
  list-style: none;
}

/* What the user has already lies on a surface, and what can be added does not. */
.there {
  padding-block: var(--space-1);
  border-radius: var(--radius-large);
  background: var(--bg-hover);
}

.added {
  display: flex;
  flex: none;
  align-items: center;
  gap: var(--space-1);
  color: var(--text-success);
  font-size: 12px;
}

.item {
  display: flex;
  align-items: center;
  gap: var(--space-4);
  min-width: 0;
  height: 64px;
  padding-inline: var(--space-3);
  border-radius: var(--radius-large);
  transition: background-color var(--duration-fast) var(--ease-out);
}

.item:is(:hover, :focus-within) {
  background: var(--bg-hover);
}

.item-logo {
  flex: none;
}

.text {
  display: grid;
  flex: 1;
  gap: 2px;
  min-width: 0;
}

.name,
.description {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.name {
  font-weight: 500;
}

.website {
  color: inherit;
  text-decoration: none;
}

.website:hover {
  text-decoration: underline;
  text-underline-offset: 3px;
}

.description {
  color: var(--text-tertiary);
  font-size: 12px;
}

.action {
  display: flex;
  flex: none;
  align-items: center;
  gap: var(--space-1);
  height: 28px;
  padding-inline: var(--space-3);
  border: 0;
  border-radius: 14px;
  background: var(--bg-hover);
  color: var(--text-primary);
  font-size: 12px;
  font-weight: 500;
  text-decoration: none;
  transition: background-color var(--duration-fast) var(--ease-out);
}

.action:hover {
  background: var(--bg-selected);
}

.action:disabled {
  opacity: 0.4;
  pointer-events: none;
}

.note,
.problem {
  margin: var(--space-1) 0 0;
  color: var(--text-tertiary);
  font-size: 12px;
}

.search ~ .note,
.problem {
  margin-top: var(--space-4);
}

.problem {
  display: flex;
  align-items: center;
  gap: var(--space-3);
  color: var(--text-danger);
}

@container add-agent (max-width: 600px) {
  .grid {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
