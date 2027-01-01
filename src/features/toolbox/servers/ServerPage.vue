<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, shallowRef, useTemplateRef } from "vue";
import { ArrowLeft } from "reicon-vue";
import { tokenCount } from "../../../lib/token-count";
import Button from "../../../ui/Button.vue";
import ConfirmDialog from "../../../ui/ConfirmDialog.vue";
import IconButton from "../../../ui/IconButton.vue";
import NameTile from "../../../ui/NameTile.vue";
import Switch from "../../../ui/Switch.vue";
import { useTerminalsStore } from "../../terminal/terminals-store";
import BrowserSettings from "./BrowserSettings.vue";
import { BROWSER, serversApi, type Server } from "./api";
import { writeRuns } from "./read-server";
import { useServersStore } from "./servers-store";

/** One server: whether it works, its tools and its values. */
const { server } = defineProps<{ server: Server }>();
const emit = defineEmits<{ close: []; edit: [] }>();

const store = useServersStore();
const terminals = useTerminalsStore();
const page = useTemplateRef<HTMLElement>("page");
const problem = shallowRef("");
/** What it is busy with. */
const doing = shallowRef<"check" | "signIn" | null>(null);
const isRemoving = shallowRef(false);

const tokens = computed(() => server.tools?.reduce((sum, tool) => sum + tool.tokens, 0) ?? 0);
const status = computed(() => {
  if (server.installCommand) return "It needs agent-browser, a free program with a browser for agents.";
  if (doing.value === "signIn") return "Sign in with the browser, then come back.";
  if (doing.value === "check") return "Asking for its tools…";
  if (server.needsSignIn) return "It needs you to sign in.";
  if (server.problem) return server.problem;
  if (!server.tools) return "Not started yet.";
  if (server.tools.length === 0) return "It works, but has no tools.";
  const count = server.tools.length === 1 ? "One tool" : `${server.tools.length} tools`;
  return `${count}, about ${tokenCount(tokens.value)} tokens in the context of each chat.`;
});
const isBroken = computed(() => !doing.value && (!!server.problem || server.needsSignIn));

async function run(what: "check" | "signIn" | null, work: () => Promise<unknown>) {
  if (doing.value) return;
  [doing.value, problem.value] = [what, ""];
  try {
    await work();
  } catch (reason) {
    problem.value = store.textOf(reason);
  } finally {
    doing.value = null;
  }
}

const check = () => run("check", () => store.check(server.id));
const signIn = () => run("signIn", () => store.signIn(server.id));

async function cancelSignIn() {
  try {
    await serversApi.cancelSignIn();
  } catch (reason) {
    problem.value = store.textOf(reason);
  }
}

/** The name of the value that gets a new one. */
const replacing = shallowRef<string | null>(null);
const newValue = shallowRef("");

async function beginReplace(name: string) {
  [replacing.value, newValue.value] = [name, ""];
  await nextTick();
  page.value?.querySelector<HTMLInputElement>("input[type=password]")?.focus();
}

async function replace() {
  const name = replacing.value;
  if (!name || !newValue.value) return;
  await run(null, async () => {
    await store.save(server.id, {
      name: server.name,
      runs: server.runs,
      values: server.values.map((known): [string, string | null] => [known, known === name ? newValue.value : null]),
      isForProject: server.project !== null,
    });
    [replacing.value, newValue.value] = [null, ""];
  });
  if (!problem.value) await check();
}

async function remove() {
  isRemoving.value = false;
  await run(null, async () => {
    await store.remove(server.id);
    emit("close");
  });
}

function handleEscape() {
  if (replacing.value) replacing.value = null;
  else emit("close");
}

onMounted(() => {
  page.value?.querySelector<HTMLElement>("button")?.focus({ preventScroll: true });
  // The user agreed that it runs, so this asks nothing.
  if (server.isOn && !server.installCommand && !server.tools && !server.problem) void check();
});
onBeforeUnmount(() => {
  if (doing.value === "signIn") void cancelSignIn();
});
</script>

<template>
  <section ref="page" class="page" :aria-label="server.name" @keydown.esc="handleEscape">
    <header class="header">
      <IconButton :icon="ArrowLeft" label="Back to the servers" @click="emit('close')" />
      <NameTile :name="server.name" />
      <h2 class="heading">{{ server.id === BROWSER ? "Browser" : server.name }}</h2>
      <Switch
        :aria-label="`Use ${server.name}`"
        :model-value="server.isOn"
        @update:model-value="store.setOn(server, $event)"
      />
    </header>

    <div class="body">
      <p v-if="server.id !== BROWSER" class="code runs">{{ writeRuns(server.runs) }}</p>
      <p v-if="server.id === BROWSER" class="about">
        Agents open pages, click and look at them, such as to test what they build. Each chat has a browser of its own,
        apart from yours. You see it next to the chat, and can use it too.
      </p>
      <p v-else class="about">{{ server.project ? "Only in this project" : "In all projects" }}</p>

      <div class="status" :class="{ broken: isBroken }" role="status">
        <span class="status-text">{{ status }}</span>
        <Button v-if="server.installCommand" variant="primary" @click="terminals.request(server.installCommand)">
          Install
        </Button>
        <Button v-else-if="doing === 'signIn'" @click="cancelSignIn">Cancel</Button>
        <Button v-else-if="server.needsSignIn && !doing" variant="primary" @click="signIn">Sign in</Button>
        <Button v-else :disabled="!!doing" @click="check">{{
          server.tools || server.problem ? "Check again" : "Check"
        }}</Button>
      </div>
      <p v-if="problem || store.problem" class="about problem" role="alert">{{ problem || store.problem }}</p>

      <template v-if="server.id === BROWSER && !server.installCommand">
        <h3 class="label">Settings</h3>
        <BrowserSettings @changed="store.isChanged = true" />
      </template>

      <template v-if="server.values.length > 0">
        <h3 class="label">{{ server.runs.type === "address" ? "Headers" : "Variables" }}</h3>
        <ul class="rows">
          <li v-for="name in server.values" :key="name" class="row">
            <span class="code row-name">{{ name }}</span>
            <template v-if="replacing === name">
              <input
                v-model="newValue"
                class="input code new-value"
                type="password"
                placeholder="New value"
                :aria-label="`New value of ${name}`"
                autocomplete="off"
                @keydown.enter="replace"
              />
              <Button variant="primary" :disabled="!newValue" @click="replace">Save</Button>
            </template>
            <template v-else>
              <span class="set">Set</span>
              <button type="button" class="back" :aria-label="`Replace ${name}`" @click="beginReplace(name)">
                Replace
              </button>
            </template>
          </li>
        </ul>
      </template>

      <template v-if="server.tools && server.tools.length > 0">
        <h3 class="label">Tools</h3>
        <ul class="rows tools">
          <li v-for="tool in server.tools" :key="tool.name" class="tool">
            <span class="tool-name">
              <span class="code">{{ tool.name }}</span>
              <span class="set" title="About how much of the context it takes">{{ tokenCount(tool.tokens) }}</span>
            </span>
            <span v-if="tool.description" class="description" :title="tool.description">{{ tool.description }}</span>
          </li>
        </ul>
      </template>
    </div>

    <footer v-if="server.id !== BROWSER" class="actions">
      <button type="button" class="back remove" @click="isRemoving = true">Remove</button>
      <Button v-if="server.isSignedIn" @click="run(null, () => store.signOut(server.id))">Sign out</Button>
      <Button @click="emit('edit')">Edit</Button>
    </footer>

    <ConfirmDialog
      v-if="isRemoving"
      :title="`Remove ${server.name}?`"
      confirm-label="Remove"
      is-danger
      @confirm="remove"
      @cancel="isRemoving = false"
    >
      New chats do not get its tools any more.
      {{ server.values.length > 0 || server.isSignedIn ? "What the keychain has for it is removed too." : "" }}
    </ConfirmDialog>
  </section>
</template>

<style scoped src="../../../ui/list-page.css"></style>
<style scoped src="./server-step.css"></style>
<style scoped>
.runs {
  margin: 0;
  color: var(--text-secondary);
  line-height: 1.6;
  overflow-wrap: anywhere;
  user-select: text;
}

.status {
  display: flex;
  align-items: center;
  gap: var(--space-4);
  margin-top: var(--space-4);
  padding: var(--space-2) var(--space-2) var(--space-2) var(--space-3);
  border-radius: var(--radius-large);
  background: var(--bg-hover);
}

.status-text {
  flex: 1;
  min-width: 0;
  overflow-wrap: anywhere;
  user-select: text;
}

.broken .status-text {
  color: var(--text-warning);
}

.rows {
  margin: 0;
  padding: 0;
  list-style: none;
}

.row {
  display: flex;
  align-items: center;
  gap: var(--space-3);
  min-height: var(--control-size);
}

.row-name {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
}

.set {
  color: var(--text-tertiary);
  font-size: 12px;
}

.row .back {
  color: var(--text-secondary);
}

.new-value {
  flex: 1.5;
  height: var(--control-size);
}

.tools {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
  gap: var(--space-2);
}

.tool {
  display: grid;
  align-content: start;
  gap: var(--space-1);
  min-width: 0;
  padding: 10px var(--space-3);
  border-radius: var(--radius-medium);
  background: var(--bg-hover);
}

.tool-name {
  display: flex;
  justify-content: space-between;
  gap: var(--space-2);
}

.tool-name > .code {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.description {
  display: -webkit-box;
  overflow: hidden;
  color: var(--text-tertiary);
  font-size: 12px;
  line-height: 1.5;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
}

.remove {
  margin-right: auto;
  color: var(--text-tertiary);
}

.remove:hover {
  color: var(--text-danger);
}
</style>
