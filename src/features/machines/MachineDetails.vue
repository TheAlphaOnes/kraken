<script setup lang="ts">
import { computed, onMounted, shallowRef } from "vue";
import Button from "../../ui/Button.vue";
import ConfirmDialog from "../../ui/ConfirmDialog.vue";
import CopyButton from "../../ui/CopyButton.vue";
import AgentLogo from "../chat/AgentLogo.vue";
import { quotePaths } from "../terminal/shell-quote";
import { useTerminalsStore } from "../terminal/terminals-store";
import { machineApi, type About, type AgentThere, type Job } from "./api";
import { memoryText, systemName, useMachinesStore } from "./machines-store";

/** One machine: its agents, what runs there, its name and the way out. */
const { name } = defineProps<{ name: string }>();
const emit = defineEmits<{ renamed: [name: string]; removed: [] }>();

const machines = useMachinesStore();
const terminals = useTerminalsStore();

const FULL = "hop mode full";
const STATES = { ready: "Ready", signedOut: "Not signed in", missing: "Not installed" };

/** What it told before stands there at once, while it is asked again. */
const about = shallowRef<About | null>(machines.looks.get(name) ?? null);
const jobs = shallowRef<Job[] | null>(null);
const problem = shallowRef("");
const isLooking = shallowRef(false);

const facts = computed(() => {
  if (!about.value) return [];
  const { system, arch, cores, memory, hop } = about.value;
  return [
    { label: "System", value: systemName(system), more: arch },
    { label: "Processor", value: cores && `${cores} cores` },
    { label: "Memory", value: memory && memoryText(memory) },
    { label: "Connection", value: "hop", more: hop },
  ].filter(({ value }) => value);
});
/** Those that work or could work, before the others. */
const agents = computed(() => [
  ...(about.value?.agents.filter(({ state }) => state !== "missing") ?? []),
  ...(about.value?.agents.filter(({ state }) => state === "missing") ?? []),
]);

async function look() {
  if (isLooking.value) return;
  isLooking.value = true;
  problem.value = "";
  try {
    [about.value, jobs.value] = await Promise.all([machines.look(name), machineApi.jobs(name)]);
  } catch (reason) {
    [about.value, jobs.value] = [null, null];
    problem.value = String(reason);
  } finally {
    isLooking.value = false;
  }
}
onMounted(look);

/** In a terminal, because the user has to answer. The shell of the user there knows where the programs are. */
function run({ command }: AgentThere) {
  if (command) terminals.request(`hop exec --tty ${quotePaths([name])} -- sh -c '"$SHELL" -lic "${command}"'`);
}

const stopping = shallowRef<string | null>(null);
async function stop({ id }: Job) {
  stopping.value = id;
  try {
    await machineApi.stopJob(name, id);
    jobs.value = await machineApi.jobs(name);
  } catch (reason) {
    problem.value = String(reason);
  } finally {
    stopping.value = null;
  }
}

const newName = shallowRef(name);
const nameProblem = shallowRef("");
const isRenaming = shallowRef(false);
async function rename() {
  const wanted = newName.value.trim();
  if (isRenaming.value || !wanted || wanted === name) return;
  isRenaming.value = true;
  nameProblem.value = "";
  try {
    await machines.rename(name, wanted);
    emit("renamed", wanted);
  } catch (reason) {
    nameProblem.value = String(reason);
  } finally {
    isRenaming.value = false;
  }
}

const isRemoving = shallowRef(false);
const worktrees = computed(() => [...machines.places.values()].filter((machine) => machine === name).length);
async function remove() {
  isRemoving.value = false;
  try {
    await machines.remove(name);
    emit("removed");
  } catch (reason) {
    problem.value = String(reason);
  }
}
</script>

<template>
  <div>
    <section class="part">
      <div class="state" role="status">
        <dl v-if="facts.length > 0" class="facts">
          <div v-for="{ label, value, more } in facts" :key="label" class="fact">
            <dt class="about">{{ label }}</dt>
            <dd class="value">
              {{ value }} <span v-if="more" class="about">{{ more }}</span>
            </dd>
          </div>
        </dl>
        <p v-else class="grow">{{ isLooking ? "Looking for it…" : "Does not answer" }}</p>
        <Button :disabled="isLooking" @click="look">{{ isLooking ? "Looking…" : "Look again" }}</Button>
      </div>
      <p v-if="problem" class="problem" role="alert">{{ problem }}</p>
      <template v-if="about && about.mode !== 'full'">
        <p class="note">
          No chat can work there yet, because this computer has no full access. If agents may do all that your user can
          do there, run this on it:
        </p>
        <div class="line">
          <code class="command">{{ FULL }}</code>
          <CopyButton :text="FULL" label="Copy the command" />
        </div>
      </template>
    </section>

    <section v-if="agents.length > 0" class="part">
      <h2 class="title">Agents there</h2>
      <p class="note">They use the programs and the logins of that computer.</p>
      <ul class="list">
        <li v-for="agent in agents" :key="agent.id" class="row" :class="{ missing: agent.state === 'missing' }">
          <AgentLogo :agent="agent.id" :size="18" />
          <span class="grow">{{ agent.name }}</span>
          <span class="about">{{ STATES[agent.state] }}</span>
          <Button v-if="agent.command" :title="agent.command" @click="run(agent)">
            {{ agent.state === "missing" ? "Install" : "Sign in" }}
          </Button>
        </li>
      </ul>
    </section>

    <section v-if="jobs" class="part">
      <h2 class="title">What runs there</h2>
      <p class="note">
        {{ jobs.length === 0 ? "Nothing that this computer started." : "Started from this computer." }}
      </p>
      <ul v-if="jobs.length > 0" class="list">
        <li v-for="job in jobs" :key="job.id" class="row">
          <span class="grow code" :title="`${job.command}\n${job.folder}`">{{ job.command }}</span>
          <Button :disabled="stopping === job.id" :aria-label="`Stop ${job.command}`" @click="stop(job)">
            {{ stopping === job.id ? "Stopping…" : "Stop" }}
          </Button>
        </li>
      </ul>
    </section>

    <form class="part" @submit.prevent="rename">
      <h2 class="title">Name</h2>
      <div class="line">
        <input
          v-model="newName"
          class="field"
          type="text"
          maxlength="40"
          aria-label="Name of the machine"
          autocomplete="off"
          spellcheck="false"
        />
        <Button type="submit" :disabled="isRenaming || !newName.trim() || newName.trim() === name">Rename</Button>
      </div>
      <p v-if="nameProblem" class="problem" role="alert">{{ nameProblem }}</p>
    </form>

    <div class="part">
      <Button variant="danger" @click="isRemoving = true">Remove this machine</Button>
    </div>

    <ConfirmDialog
      v-if="isRemoving"
      :title="`Remove ${name}?`"
      confirm-label="Remove"
      is-danger
      @confirm="remove"
      @cancel="isRemoving = false"
    >
      This computer loses its access, and what it runs there stops.
      <template v-if="worktrees > 0">
        The chats of {{ worktrees === 1 ? "one worktree" : `${worktrees} worktrees` }} go on here, with the files that
        are here. Their folders there stay.
      </template>
    </ConfirmDialog>
  </div>
</template>

<style scoped src="./machine-page.css"></style>
<style scoped>
.state,
.row {
  display: flex;
  align-items: center;
  gap: var(--space-3);
}

.facts {
  display: flex;
  flex: 1;
  flex-wrap: wrap;
  gap: var(--space-3) calc(var(--space-6) + var(--space-2));
  min-width: 0;
  margin: 0;
}

.value {
  margin: 2px 0 0;
  font-size: var(--text-heading);
  font-weight: 600;
}

.value .about {
  font-weight: 400;
}

.grow {
  flex: 1;
  min-width: 0;
  margin: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.list {
  margin: var(--space-2) 0 0;
  padding: 0;
  list-style: none;
}

.row {
  min-height: 40px;
}

.about,
.missing {
  color: var(--text-tertiary);
}

.about {
  font-size: 12px;
}
</style>
