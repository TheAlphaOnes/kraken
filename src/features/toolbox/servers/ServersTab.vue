<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, shallowRef, useId, useTemplateRef, watch } from "vue";
import { Magnifier } from "reicon-vue";
import { storeToRefs } from "pinia";
import { hasMainModifier, shortcutLabel } from "../../../lib/platform";
import Button from "../../../ui/Button.vue";
import NameTile from "../../../ui/NameTile.vue";
import Switch from "../../../ui/Switch.vue";
import { useChatsStore } from "../../chat/chats-store";
import OpenProject from "../../project/OpenProject.vue";
import { useProjectStore } from "../../project/project-store";
import { BROWSER, type Clash, type Server } from "./api";
import ImportServers from "./ImportServers.vue";
import ServerForm from "./ServerForm.vue";
import ServerPage from "./ServerPage.vue";
import { useServersStore } from "./servers-store";

/** The servers of the user, set up once for all agents. */
const store = useServersStore();
const chats = useChatsStore();
const { openPath } = storeToRefs(useProjectStore());
const id = useId();
const field = useTemplateRef<HTMLInputElement>("field");
const list = useTemplateRef<HTMLElement>("list");

/** What stands in the place of the list. The id is the one of a server. */
type Step = { type: "add" } | { type: "import" } | { type: "server"; id: string } | { type: "edit"; id: string };
const step = shallowRef<Step | null>(null);
const chosen = computed(() => {
  const now = step.value;
  return now && "id" in now ? store.servers.find((server) => server.id === now.id) : undefined;
});

/** The browser is always there. */
const hasOwn = computed(() => store.servers.some(({ id }) => id !== BROWSER));

const query = shallowRef("");
const shown = computed(() => {
  const wanted = query.value.trim().toLowerCase();
  const tools = ({ tools }: Server) => tools?.map(({ name }) => name).join(" ") ?? "";
  return store.servers.filter((server) =>
    `${server.name} ${server.line} ${tools(server)}`.toLowerCase().includes(wanted),
  );
});
const groupOf = ({ id, project }: Server) => (id === BROWSER ? "Built in" : project ? "This project" : "All projects");

/** Alone, the browser only lights up when the user points at it or comes with the keyboard. */
const activeId = shallowRef("");
const activeIndex = computed(() =>
  Math.max(
    0,
    shown.value.findIndex((server) => server.id === activeId.value),
  ),
);

function stateOf(server: Server): { text: string; isProblem?: boolean } {
  const { isOn, problem, needsSignIn, tools, installCommand } = server;
  if (installCommand) return { text: "Not installed" };
  if (!isOn) return { text: "Off" };
  if (needsSignIn) return { text: "Needs a sign-in", isProblem: true };
  if (problem) return { text: "Does not work", isProblem: true };
  return { text: tools ? `${tools.length} ${tools.length === 1 ? "tool" : "tools"}` : "" };
}

/** What it gives to the agents, or where it comes from while that is not known. */
const aboutOf = ({ id, tools, line }: Server) =>
  id === BROWSER
    ? "Agents open pages, click and test what they build"
    : tools?.length
      ? tools.map(({ name }) => name.replace(/_/g, " ")).join(", ")
      : line;

const dotOf = (server: Server) => (!server.isOn ? "off" : stateOf(server).isProblem ? "fails" : "works");

function handleKey(event: KeyboardEvent) {
  if (event.isComposing) return;
  const { length } = shown.value;
  const move = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
  const server = shown.value[activeIndex.value];
  if (move !== 0 && length > 0) activeId.value = shown.value[(activeIndex.value + move + length) % length].id;
  else if (event.key === "Enter" && server && hasMainModifier(event)) void store.setOn(server, !server.isOn);
  else if (event.key === "Enter" && server) step.value = { type: "server", id: server.id };
  else if (event.key === "Escape" && query.value) query.value = "";
  else return;
  event.preventDefault();
}

watch(query, () => (activeId.value = ""));
watch(activeIndex, () => list.value?.querySelector("[aria-selected=true]")?.scrollIntoView({ block: "nearest" }), {
  flush: "post",
});

async function focusList() {
  await nextTick();
  (field.value ?? list.value)?.focus({ preventScroll: true });
  if (!hasOwn.value) activeId.value = "";
}

function goBack() {
  step.value = null;
  void focusList();
}

// It can be removed, or belong to another project.
watch([openPath, chosen], () => {
  if (step.value && "id" in step.value && !chosen.value && store.isLoaded) step.value = null;
});

function clashText({ agent, names, isManaged }: Clash): string {
  if (isManaged) return `${agent} gets no servers from here, because your organization decides them.`;
  return `${agent} has its own ${names.map((name) => `“${name}”`).join(", ")} and uses ${names.length === 1 ? "that one" : "those"}.`;
}

/** An agent that already runs keeps the servers that it started with. */
const isLate = computed(() => store.isChanged && chats.allChats().some(({ session }) => session));

const load = () => void store.load();
watch(() => store.isLoaded, focusList);
onMounted(() => {
  load();
  void focusList();
  // A chat can have started a server meanwhile.
  window.addEventListener("focus", load);
});
onBeforeUnmount(() => window.removeEventListener("focus", load));
</script>

<template>
  <OpenProject v-if="!openPath" />
  <ServerForm v-else-if="step?.type === 'add'" @close="goBack" />
  <ImportServers v-else-if="step?.type === 'import'" @close="goBack" />
  <ServerForm
    v-else-if="step?.type === 'edit' && chosen"
    :server="chosen"
    @close="step = { type: 'server', id: chosen.id }"
  />
  <ServerPage
    v-else-if="step?.type === 'server' && chosen"
    :key="chosen.id"
    :server="chosen"
    @close="goBack"
    @edit="step = { type: 'edit', id: chosen.id }"
  />

  <section v-else class="page" aria-label="Servers">
    <div v-if="hasOwn" class="top">
      <label class="search">
        <Magnifier :size="16" aria-hidden="true" />
        <input
          ref="field"
          v-model="query"
          class="field"
          type="text"
          role="combobox"
          placeholder="Search servers"
          aria-label="Search servers"
          aria-expanded="true"
          :aria-controls="id"
          :aria-activedescendant="shown.length > 0 ? `${id}-${activeIndex}` : undefined"
          autocomplete="off"
          spellcheck="false"
          @keydown="handleKey"
        />
      </label>
      <button type="button" class="back import" @click="step = { type: 'import' }">Import</button>
      <Button @click="step = { type: 'add' }">Add a server</Button>
    </div>

    <div v-else-if="store.isLoaded" class="empty">
      <h2 class="empty-title">Set up a server once, for all agents</h2>
      <p class="empty-text">
        Servers give tools to an agent, such as your issues, a database or the documentation of a library. Every agent
        in KrakenCode gets the ones that you add here.
      </p>
      <div class="empty-actions">
        <Button variant="primary" @click="step = { type: 'add' }">Add a server</Button>
        <Button @click="step = { type: 'import' }">Import from your agents</Button>
      </div>
    </div>

    <p v-if="store.problem" class="note problem" role="alert">{{ store.problem }}</p>

    <!-- Pressing the mouse here must not take the focus out of the search. Without a search, the list has it. -->
    <div
      :id="id"
      ref="list"
      class="list"
      role="listbox"
      aria-label="Servers"
      :tabindex="hasOwn ? undefined : 0"
      :aria-activedescendant="hasOwn ? undefined : `${id}-${activeIndex}`"
      @mousedown.prevent
      @focus="activeId ||= BROWSER"
      @keydown="hasOwn || handleKey($event)"
    >
      <template v-for="(server, i) in shown" :key="server.id">
        <p v-if="i === 0 || groupOf(server) !== groupOf(shown[i - 1])" class="group-name" role="presentation">
          {{ groupOf(server) }}
        </p>
        <div
          :id="`${id}-${i}`"
          class="entry rich"
          :class="{ active: i === activeIndex && (hasOwn || activeId), off: !server.isOn }"
          role="option"
          :aria-selected="i === activeIndex"
          @mousemove="activeId = server.id"
          @mouseleave="hasOwn || (activeId = '')"
          @click="step = { type: 'server', id: server.id }"
        >
          <NameTile :name="server.name" :state="dotOf(server)" />
          <span class="lines">
            <span class="title">{{ server.id === BROWSER ? "Browser" : server.name }}</span>
            <span class="second">
              <span
                v-if="stateOf(server).text"
                :class="{ warn: stateOf(server).isProblem }"
                :title="server.problem ?? undefined"
                >{{ stateOf(server).text }}</span
              >
              <span class="long" :title="server.line">{{ aboutOf(server) }}</span>
            </span>
          </span>
          <Switch
            tabindex="-1"
            :aria-label="`Use ${server.name}`"
            :model-value="server.isOn"
            @click.stop
            @update:model-value="store.setOn(server, $event)"
          />
        </div>
      </template>
      <p v-if="store.isLoaded && shown.length === 0" class="note">No server matches “{{ query.trim() }}”.</p>
      <p v-for="clash in store.clashes" :key="clash.agent" class="note">{{ clashText(clash) }}</p>
    </div>

    <footer class="footer">
      <span class="hint">{{ isLate ? "Open chats get the changes when their agent starts again." : "" }}</span>
      <span class="keys" aria-hidden="true">
        <span><kbd>↑</kbd><kbd>↓</kbd> Choose</span>
        <span><kbd>↵</kbd> Open</span>
        <span
          ><kbd>{{ shortcutLabel("↵") }}</kbd> On or off</span
        >
      </span>
    </footer>
  </section>
</template>

<style scoped src="../../../ui/list-page.css"></style>
<style scoped src="../../../ui/rich-rows.css"></style>
<style scoped>
.page {
  padding-top: var(--space-3);
}

.top {
  display: flex;
  flex: none;
  align-items: center;
  gap: var(--space-4);
  padding-right: var(--space-3);
}

.search {
  flex: 1;
}

.import {
  color: var(--text-secondary);
}

/* The active row shows where the keyboard is. */
.list {
  outline: none;
}

.off .title {
  color: var(--text-tertiary);
}

.group-name:first-child {
  padding-top: var(--space-2);
}

.empty {
  max-width: 460px;
  padding: var(--space-3) var(--space-3) var(--space-6);
}

.empty-title {
  margin: 0;
  font-size: var(--text-body);
  font-weight: 600;
}

.empty-text {
  margin: var(--space-2) 0 0;
  color: var(--text-secondary);
  line-height: 1.55;
}

.empty-actions {
  display: flex;
  gap: var(--space-2);
  margin-top: var(--space-6);
}
</style>
