<script setup lang="ts">
import { computed, h } from "vue";
import type { IconComponent } from "reicon-vue";
import ContextMenu, { type MenuItem } from "../../ui/ContextMenu.vue";
import AgentLogo from "./AgentLogo.vue";
import type { Agent } from "./agents/agent";
import { useAgentsStore } from "./agents/agents-store";
import { useChatsStore, type Assignee, type Chat } from "./chats-store";

/** Who gets a message in place of the agent of the chat: a subagent that is done, or a new one. */
const { chat, x, y } = defineProps<{ chat: Chat; x: number; y: number }>();
const emit = defineEmits<{ choose: [to: Assignee]; close: [isCancelled: boolean] }>();

const MOST_EARLIER = 5;
const LONGEST_NAME = 36;

const agents = useAgentsStore();
const chats = useChatsStore();

const own = computed(() => agents.agentOf(chat.setup));
const kindOf = (id: string) => id.split("@")[0];
/** Another account must not work for this one, see `accounts.rs`. */
const members = computed(() => [
  own.value,
  ...agents.kept.filter(({ id, accountOf }) => !accountOf && kindOf(id) !== kindOf(own.value.id)),
]);
agents.loadListings(members.value);

/** The menu only gives it a size, as it does with every icon. */
const logoOf = (agent: string) =>
  (({ size }: { size: number }) => h(AgentLogo, { agent, size })) as unknown as IconComponent;
const short = (text: string) => (text.length > LONGEST_NAME ? `${text.slice(0, LONGEST_NAME)}…` : text);

function newOne(agent: Agent): MenuItem {
  const { type } = agents.listingOf(agent);
  const { model } = agent === own.value ? chat.setup : agents.newSetup(agent.id);
  return {
    label: [`New ${agent.name} subagent`, model?.name].filter(Boolean).join(", "),
    icon: logoOf(agent.id),
    reason: type === "missing" ? "Not installed" : type === "signedOut" ? "Not signed in" : undefined,
    run: () => emit("choose", { agent: agent.id, model: model?.id, effort: model?.effort }),
  };
}

/** The last work of each one stands for it. One that works is not offered. */
const earlier = computed(() => {
  const last = new Map(chats.listedSubagents(chat).map((subagent) => [subagent.session, subagent]));
  return [...last.values()]
    .filter(
      ({ session, provider, status }) =>
        session && status !== "running" && members.value.some(({ id }) => id === provider),
    )
    .slice(-MOST_EARLIER)
    .reverse();
});

const items = computed((): MenuItem[] => [
  ...earlier.value.map(({ provider: agent = "", session, model, effort, task }) => ({
    label: `Go on with “${short(task)}”`,
    icon: logoOf(agent),
    run: () => emit("choose", { agent, session, model, effort }),
  })),
  ...members.value.map(newOne),
]);
</script>

<template>
  <ContextMenu :x="x" :y="y" is-above :items="items" label="Give to a subagent" @close="emit('close', $event)" />
</template>
