<script setup lang="ts">
import {
  computed,
  nextTick,
  onBeforeUnmount,
  onMounted,
  shallowReactive,
  shallowRef,
  useTemplateRef,
  watch,
} from "vue";
import { ChevronRight, Laptop, Plus, Server } from "reicon-vue";
import { isMac } from "../../lib/platform";
import ConfirmDialog from "../../ui/ConfirmDialog.vue";
import ContextMenu, { type MenuItem } from "../../ui/ContextMenu.vue";
import AgentLogo from "../chat/AgentLogo.vue";
import { useAgentsStore } from "../chat/agents/agents-store";
import { useChatsStore, type Chat } from "../chat/chats-store";
import { gitOf } from "../project/git-api";
import MachineChat from "./MachineChat.vue";
import { factsOf, useMachinesStore } from "./machines-store";
import { useCarriedChat } from "./use-carried-chat";

/**
 * A map of the computers of the user, and of the chats that work on each. A chat is carried to another computer, or
 * sent there from its menu, and its agent goes on there.
 */
const machines = useMachinesStore();
const chats = useChatsStore();
const agents = useAgentsStore();

/** The name of this computer on the map. No machine has an empty name. */
const HERE = "";
const HERE_NAME = isMac ? "This Mac" : "This computer";
/** So many more chats of this computer with each click. */
const FEW = 5;

const map = useTemplateRef<HTMLElement>("map");

/** Where a chat is on its way to. */
const moving = shallowReactive(new Map<string, string>());
/** Those that the user moved stay in view, also when they are old. */
const moved = shallowReactive(new Set<string>());
const most = shallowRef(FEW);
const problem = shallowRef("");

const nodeOf = (chat: Chat) => moving.get(chat.id) ?? machines.machineOf(chat.worktree) ?? HERE;
const chatsOf = computed(() => {
  const all = new Map<string, Chat[]>();
  for (const chat of chats.allChats()) {
    const node = nodeOf(chat);
    all.set(node, [...(all.get(node) ?? []), chat]);
  }
  return all;
});
const allHere = computed(() => chatsOf.value.get(HERE) ?? []);
const here = computed(() => allHere.value.filter(({ id }, i) => i < most.value || moved.has(id)));

const rows = computed(() =>
  machines.machines.map(({ name, address }) => {
    const about = machines.looks.get(name);
    const own = chatsOf.value.get(name) ?? [];
    return {
      name,
      isOnline: machines.states.get(name)?.online ?? false,
      state: machines.stateText(name) || address,
      facts: about ? factsOf(about) : "",
      agents: about?.agents.filter(({ state }) => state === "ready") ?? [],
      chats: own,
      isBusy: own.some(({ id, isWorking }) => isWorking || moving.has(id)),
    };
  }),
);

/** Why no chat can go there now. */
function refusal(name: string): string {
  if (name === HERE) return "";
  const state = machines.states.get(name);
  if (!state) return machines.isAsking ? `Still looking for ${name}.` : `Nobody knows yet whether ${name} is there.`;
  if (!state.online) return `${name} does not answer.`;
  return state.mode === "full" ? "" : `${name} gives agents no full access yet. Its page says how.`;
}

const canMove = (chat: Chat) => chats.canMove(chat) && !moving.has(chat.id);

/** It waits for a yes, because background tasks end with the program of the agent. */
const asked = shallowRef<{ chat: Chat; node: string } | null>(null);
const tasks = computed(() => (asked.value ? chats.runningTasks(asked.value.chat).length : 0));

function send(id: string, node: string): void {
  const chat = chats.chatOf(id);
  if (!chat || !canMove(chat) || nodeOf(chat) === node) return;
  problem.value = refusal(node);
  if (problem.value) return;
  if (chats.runningTasks(chat).length > 0) asked.value = { chat, node };
  else void move(chat, node);
}

function confirm(): void {
  if (asked.value) void move(asked.value.chat, asked.value.node);
  asked.value = null;
}

async function move(chat: Chat, node: string): Promise<void> {
  // All chats of a worktree go together.
  const ids = chat.worktree ? chats.chatsIn(chat.worktree).map(({ id }) => id) : [chat.id];
  for (const id of ids) {
    moving.set(id, node);
    moved.add(id);
  }
  problem.value = "";
  try {
    if (chat.worktree) await chats.moveToMachine(chat.id, node || undefined);
    else {
      // The files of a machine come from Git, in a worktree that the chat gets now.
      const git = gitOf(chat.project);
      const head = await git.head();
      if (!head?.commit)
        throw new Error("Its project needs Git and a first commit, because the files go there with Git.");
      const changes = (await git.changes()) ?? [];
      await chats.moveToNew(chat.id, head.commit, changes.length > 0, node);
    }
    // The store tells it there, also for the chat itself.
    problem.value = chats.error ?? "";
  } catch (reason) {
    problem.value = `“${chat.title}” stays where it is. ${reason instanceof Error ? reason.message : String(reason)}`;
  } finally {
    for (const id of ids) moving.delete(id);
  }
}

const { carried, over, press } = useCarriedChat(map, send);
const carriedChat = computed(() => (carried.value ? chats.chatOf(carried.value) : null));

/** What happens when the user lets go now. */
const hint = computed(() => {
  const chat = carriedChat.value;
  if (!chat)
    return machines.machines.length > 0
      ? "Drag a chat to another computer, and its agent goes on there. The files come here too, so you see and commit everything as always."
      : "Let agents work on a server or another computer of yours. Their files come here too, so you see and commit everything as always.";
  const node = over.value;
  if (node === null || node === nodeOf(chat)) return "Drop it on another computer.";
  const reason = refusal(node);
  if (reason) return reason;
  const agent = agents.agentOf(chat.setup).name;
  const there = machines.looks.get(node)?.agents.find(({ id }) => id === chat.setup.agent.split("@")[0]);
  if (there && there.state !== "ready")
    return `${agent} is not ${there.state === "missing" ? "installed" : "signed in"} on ${node} yet. Its page helps with that.`;
  const others = chat.worktree ? chats.chatsIn(chat.worktree).length - 1 : 0;
  const along =
    others > 0 ? ` ${others === 1 ? "The other chat" : `The ${others} other chats`} of its worktree come along.` : "";
  return `${agent} goes on ${node ? `on ${node}` : "here"}. It starts anew and reads this chat first.${along}`;
});

/** The same for the keyboard, and for who does not want to drag. */
const menu = shallowRef<{ x: number; y: number; chat: Chat; element: HTMLElement } | null>(null);
function openMenu(chat: Chat, element: HTMLElement): void {
  const { left, bottom } = element.getBoundingClientRect();
  menu.value = { x: left, y: bottom + 4, chat, element };
}
const menuItems = computed<MenuItem[]>(() => {
  if (!menu.value) return [];
  const { chat } = menu.value;
  const now = nodeOf(chat);
  const places = [HERE, ...machines.machines.map(({ name }) => name)].filter((node) => node !== now);
  if (places.length === 0) return [{ label: "Add a machine", icon: Plus, run: openAdd }];
  return places.map((node) => ({
    label: node ? `Work on ${node}` : `Work on ${isMac ? "this Mac" : "this computer"}`,
    icon: node ? Server : Laptop,
    reason: refusal(node) || undefined,
    run: () => {
      send(chat.id, node);
      void nextTick(() => findIn("chat", chat.id)?.focus());
    },
  }));
});
function closeMenu(isCancelled: boolean): void {
  if (isCancelled) menu.value?.element.focus();
  menu.value = null;
}

const openAdd = () => (machines.page = { type: "add" });

const findIn = (kind: "chat" | "machine", name: string) =>
  [...(map.value?.querySelectorAll<HTMLElement>(`[data-${kind}]`) ?? [])].find(({ dataset }) => dataset[kind] === name);

/** The lines from this computer to each other one. */
const lines = shallowRef<{ name: string; path: string }[]>([]);
function drawLines(): void {
  const root = map.value;
  const from = root?.querySelector("[data-node='']")?.getBoundingClientRect();
  if (!root || !from) return;
  const { left, top } = root.getBoundingClientRect();
  const start = { x: from.right - left, y: from.top + from.height / 2 - top };
  lines.value = [...root.querySelectorAll<HTMLElement>("[data-end]")].map((end) => {
    const to = end.getBoundingClientRect();
    const [x, y] = [to.left - left, to.top + to.height / 2 - top];
    const middle = (start.x + x) / 2;
    return {
      name: end.dataset.end!,
      path: `M${start.x} ${start.y}C${middle} ${start.y} ${middle} ${y} ${x} ${y}`,
    };
  });
}
const lineKind = (name: string) => {
  const row = rows.value.find((row) => row.name === name);
  return { online: row?.isOnline, busy: row?.isBusy, target: carried.value && over.value === name && !refusal(name) };
};
const watcher = new ResizeObserver(drawLines);
watch(
  () => rows.value.map(({ name }) => name).join("\n"),
  () => {
    watcher.disconnect();
    if (!map.value) return;
    watcher.observe(map.value);
    for (const node of map.value.querySelectorAll("[data-node], [data-end]")) watcher.observe(node);
  },
  { flush: "post" },
);

const load = () => void machines.load();
onMounted(() => {
  load();
  if (map.value) watcher.observe(map.value);
  for (const node of map.value?.querySelectorAll("[data-node], [data-end]") ?? []) watcher.observe(node);
  // One can have been added in a terminal, or woken up.
  window.addEventListener("focus", load);
});
onBeforeUnmount(() => {
  watcher.disconnect();
  window.removeEventListener("focus", load);
});
// What each one is, as soon as it answers. Only once, because it asks all agents there.
watch(
  () => [...machines.states.values()].filter(({ online }) => online).map(({ name }) => name),
  (names) => names.forEach((name) => !machines.looks.has(name) && void machines.look(name).catch(() => undefined)),
  { immediate: true },
);

/** The page of the machine is closed, so the keyboard goes back to where it was. */
async function focus(name: string) {
  await nextTick();
  (findIn("machine", name) ?? map.value?.querySelector<HTMLElement>(".add"))?.focus();
}
defineExpose({ focus });
</script>

<template>
  <div class="settings">
    <div ref="map" class="map" :class="{ carrying: carried }">
      <svg class="lines" aria-hidden="true">
        <g v-for="{ name, path } in lines" :key="name" :class="lineKind(name)">
          <path class="line" :d="path" />
          <path v-if="lineKind(name).busy" class="flow" data-progress :d="path" />
        </g>
      </svg>

      <section
        class="node"
        :class="{ over: carriedChat && over === HERE && nodeOf(carriedChat) !== HERE }"
        :data-node="HERE"
        :aria-label="HERE_NAME"
      >
        <div class="head">
          <Laptop :size="18" aria-hidden="true" />
          <span class="text">
            <span class="name">{{ HERE_NAME }}</span>
            <span class="about">{{ allHere.length === 1 ? "1 chat" : `${allHere.length} chats` }}</span>
          </span>
        </div>
        <ul v-if="here.length > 0" class="chats">
          <li v-for="chat in here" :key="chat.id">
            <MachineChat
              :chat="chat"
              :can-move="canMove(chat)"
              :is-moving="moving.has(chat.id)"
              :is-carried="carried === chat.id"
              @press="press($event, chat.id)"
              @choose="openMenu(chat, $event)"
            />
          </li>
        </ul>
        <button v-if="allHere.length > here.length" type="button" class="more" @click="most += FEW">Show more</button>
      </section>

      <div class="others">
        <section
          v-for="row in rows"
          :key="row.name"
          class="node"
          :class="{
            over: carriedChat && over === row.name && nodeOf(carriedChat) !== row.name && !refusal(row.name),
            refused: carriedChat && refusal(row.name),
          }"
          :data-node="row.name"
          :data-end="row.name"
          :aria-label="row.name"
        >
          <button
            type="button"
            class="head open"
            :data-machine="row.name"
            @click="machines.page = { type: 'machine', name: row.name }"
          >
            <Server :size="18" aria-hidden="true" />
            <span class="text">
              <span class="name">{{ row.name }}</span>
              <span class="about">
                <span class="light" :class="{ online: row.isOnline }" aria-hidden="true" />{{ row.state }}
              </span>
            </span>
            <ChevronRight class="chevron" :size="14" aria-hidden="true" />
          </button>
          <div v-if="row.isOnline && (row.facts || row.agents.length > 0)" class="facts">
            <span class="fact">{{ row.facts }}</span>
            <span
              v-for="agent in row.agents"
              :key="agent.id"
              class="agent"
              role="img"
              :aria-label="`${agent.name} is ready`"
              :title="`${agent.name} is ready`"
            >
              <AgentLogo :agent="agent.id" :size="13" />
            </span>
          </div>
          <ul v-if="row.chats.length > 0" class="chats">
            <li v-for="chat in row.chats" :key="chat.id">
              <MachineChat
                :chat="chat"
                :can-move="canMove(chat)"
                :is-moving="moving.has(chat.id)"
                :is-carried="carried === chat.id"
                @press="press($event, chat.id)"
                @choose="openMenu(chat, $event)"
              />
            </li>
          </ul>
        </section>
        <button type="button" class="add" data-end="" @click="openAdd">
          <Plus :size="16" aria-hidden="true" />
          <span class="text">
            <span class="name">Add a machine</span>
            <span v-if="rows.length === 0" class="about">A server, another Mac, a Raspberry Pi</span>
          </span>
        </button>
      </div>
    </div>
    <p class="hint" role="status">{{ hint }}</p>
    <p v-if="problem || machines.error" class="hint problem" role="alert">{{ problem || machines.error }}</p>

    <ContextMenu
      v-if="menu"
      :x="menu.x"
      :y="menu.y"
      :items="menuItems"
      :label="`Where ${menu.chat.title} works`"
      @close="closeMenu"
    />
    <ConfirmDialog
      v-if="asked"
      title="Move this chat?"
      confirm-label="Move it"
      @confirm="confirm"
      @cancel="asked = null"
    >
      {{ tasks === 1 ? "1 background task" : `${tasks} background tasks` }} of this chat will stop.
    </ConfirmDialog>
  </div>
</template>

<style scoped>
.settings {
  display: grid;
  gap: var(--space-3);
  min-width: 0;
  font-size: var(--text-small);
}

.map {
  position: relative;
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
  align-items: center;
  gap: clamp(48px, 14%, 104px);
}

.map.carrying {
  cursor: grabbing;
}

.lines {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  overflow: visible;
  pointer-events: none;
}

.line,
.flow {
  fill: none;
  stroke: var(--border-strong);
  stroke-width: 1.5;
}

/* One that is not there, and the place for the next one. */
.line {
  stroke-dasharray: 3 5;
  transition: stroke var(--duration-fast) var(--ease-out);
}

.online .line {
  stroke-dasharray: none;
}

.target .line {
  stroke: var(--accent-text);
}

/* An agent works there. */
.flow {
  stroke: var(--text-running);
  stroke-dasharray: 6 18;
  stroke-linecap: round;
  animation: flow 1s linear infinite;
}

@keyframes flow {
  to {
    stroke-dashoffset: -24;
  }
}

.others {
  display: grid;
  gap: var(--space-3);
  min-width: 0;
}

.node {
  position: relative;
  min-width: 0;
  padding: var(--space-2);
  border-radius: var(--radius-large);
  background: var(--bg-hover);
  outline: 1.5px solid transparent;
  transition:
    outline-color var(--duration-fast) var(--ease-out),
    background-color var(--duration-fast) var(--ease-out),
    opacity var(--duration-fast) var(--ease-out);
}

/* What is carried lies above the other computers. */
.node:has(.carried) {
  z-index: 1;
}

.node.over {
  background: var(--bg-selected);
  outline-color: var(--accent-text);
}

.node.refused {
  opacity: 0.5;
}

.head,
.add {
  display: flex;
  align-items: center;
  gap: var(--space-3);
  width: 100%;
  min-height: 44px;
  padding: var(--space-1) var(--space-2);
  border: 0;
  border-radius: var(--radius-medium);
  background: none;
  color: inherit;
  font: inherit;
  text-align: left;
}

.head > svg,
.add > svg {
  flex: none;
}

.open {
  transition: background-color var(--duration-fast) var(--ease-out);
}

.open:hover {
  background: var(--bg-hover);
}

.text {
  display: grid;
  flex: 1;
  min-width: 0;
}

.name {
  overflow: hidden;
  font-weight: 600;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.about,
.facts {
  color: var(--text-tertiary);
  font-size: 12px;
}

.about {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

/* The words beside it say the same. */
.light {
  display: inline-block;
  width: 6px;
  height: 6px;
  margin-right: 6px;
  border-radius: 50%;
  background: var(--text-tertiary);
  vertical-align: 1px;
}

.light.online {
  background: var(--text-success);
}

.chevron {
  color: var(--text-tertiary);
}

.facts {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  padding: 0 var(--space-2) var(--space-1);
}

.fact {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.agent {
  display: flex;
  flex: none;
  color: var(--text-secondary);
}

.chats {
  display: grid;
  gap: var(--space-1);
  margin: var(--space-1) 0 0;
  padding: 0;
  list-style: none;
}

.chats > li {
  min-width: 0;
}

.more {
  margin-top: var(--space-1);
  padding: var(--space-1) var(--space-2);
  border: 0;
  border-radius: var(--radius-small);
  background: none;
  color: var(--text-tertiary);
  font: inherit;
  font-size: 12px;
}

.more:hover {
  color: var(--text-primary);
}

.add {
  min-height: 52px;
  padding-inline: var(--space-4);
  border: 1.5px dashed var(--border-strong);
  border-radius: var(--radius-large);
  color: var(--text-secondary);
  transition:
    background-color var(--duration-fast) var(--ease-out),
    color var(--duration-fast) var(--ease-out);
}

.add:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

/* Two lines, so that nothing jumps while a chat is carried. */
.hint {
  min-height: 2lh;
  margin: 0;
  color: var(--text-tertiary);
  font-size: 12px;
}

.problem {
  min-height: 0;
  color: var(--text-danger);
  overflow-wrap: anywhere;
}

/* One below the other. A line would only cross them. */
@container settings (max-width: 560px) {
  .map {
    grid-template-columns: minmax(0, 1fr);
    gap: var(--space-3);
  }

  .lines {
    display: none;
  }
}
</style>
