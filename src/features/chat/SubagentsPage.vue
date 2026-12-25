<script setup lang="ts">
import { computed, onMounted, shallowRef, useId, useTemplateRef, watch } from "vue";
import { Magnifier, StopCircle, Undo, X } from "reicon-vue";
import { formatDuration } from "../../lib/age";
import { useClock } from "../../lib/clock";
import { hasMainModifier, shortcutLabel } from "../../lib/platform";
import IconButton from "../../ui/IconButton.vue";
import AgentLogo from "./AgentLogo.vue";
import { useAgentsStore } from "./agents/agents-store";
import BrailleLoader from "./BrailleLoader.vue";
import { useChatsStore, type Chat } from "./chats-store";
import { secondsOf, type Subagent } from "./conversation";

/** The subagents of a chat, to open, stop and clear them. */
const { chat } = defineProps<{ chat: Chat }>();
const emit = defineEmits<{ close: [] }>();

const agents = useAgentsStore();
const chats = useChatsStore();
const id = useId();
const field = useTemplateRef<HTMLInputElement>("field");
const list = useTemplateRef<HTMLElement>("list");
const query = shallowRef("");

type Group = "Working" | "Finished" | "Cleared";
interface Item {
  subagent: Subagent;
  group: Group;
}

/** What the button of a row does, and the keys. */
const ACTIONS = {
  Working: { verb: "Stop", icon: StopCircle, run: (one: string) => void chats.stopSubagent(chat.id, one) },
  Finished: { verb: "Clear", icon: X, run: (one: string) => void chats.clearSubagents(chat.id, [one]) },
  Cleared: { verb: "Bring back", icon: Undo, run: (one: string) => void chats.bringBackSubagents(chat.id, [one]) },
};
const GROUPS = Object.keys(ACTIONS) as Group[];

const items = computed(() => {
  const listed = new Set(chats.listedSubagents(chat).map(({ id }) => id));
  const groupOf = ({ id, status }: Subagent): Group =>
    status === "running" ? "Working" : listed.has(id) ? "Finished" : "Cleared";
  // The last one first, in each group.
  const all = chats
    .subagentsOf(chat)
    .map((subagent): Item => ({ subagent, group: groupOf(subagent) }))
    .reverse();
  return GROUPS.flatMap((group) => all.filter((item) => item.group === group));
});
const idsIn = (group: Group) => items.value.filter((item) => item.group === group).map(({ subagent }) => subagent.id);
const working = computed(() => idsIn("Working"));
const finished = computed(() => idsIn("Finished"));
const now = useClock(() => working.value.length > 0);

const setupOf = ({ agent, provider, model, effort }: Subagent) =>
  agents.setupText(provider ?? chat.setup.agent, model, effort) || agent;

const shown = computed(() => {
  const wanted = query.value.trim().toLowerCase();
  return items.value.filter(({ subagent }) => `${subagent.task} ${setupOf(subagent)}`.toLowerCase().includes(wanted));
});

/** An id and not a position, because a row moves to another group when its subagent ends. */
const activeId = shallowRef("");
const activeIndex = computed(() =>
  Math.max(
    0,
    shown.value.findIndex(({ subagent }) => subagent.id === activeId.value),
  ),
);

/** The next row gets the keyboard, so that several can go one after the other. */
function act(index: number) {
  const { subagent, group } = shown.value[index];
  const next = shown.value[index + 1] ?? shown.value[index - 1];
  if (group !== "Working") activeId.value = next?.subagent.id ?? "";
  ACTIONS[group].run(subagent.id);
}

function handleKey(event: KeyboardEvent) {
  if (event.isComposing) return;
  const { length } = shown.value;
  const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
  if (step !== 0 && length > 0) {
    activeId.value = shown.value[(activeIndex.value + step + length) % length].subagent.id;
  } else if (event.key === "Enter" && length > 0) {
    chats.showSubagent(chat, shown.value[activeIndex.value].subagent.id);
  } else if (event.key === "Backspace" && hasMainModifier(event) && !query.value && length > 0) {
    act(activeIndex.value);
  } else if (event.key === "Escape" && query.value) query.value = "";
  else if (event.key === "Escape") emit("close");
  else return;
  event.preventDefault();
}

watch(query, () => (activeId.value = ""));
watch(
  activeIndex,
  (index) => {
    // The first one also shows the name of its group.
    if (index === 0) list.value?.scrollTo({ top: 0 });
    else list.value?.querySelector("[aria-selected=true]")?.scrollIntoView({ block: "nearest" });
  },
  { flush: "post" },
);
onMounted(() => field.value?.focus({ preventScroll: true }));
</script>

<template>
  <section class="page" aria-label="Subagents">
    <label class="search">
      <Magnifier :size="16" aria-hidden="true" />
      <input
        ref="field"
        v-model="query"
        class="field"
        type="text"
        role="combobox"
        :placeholder="`Subagents of ${chat.title}`"
        aria-label="Search subagents"
        aria-expanded="true"
        :aria-controls="id"
        :aria-activedescendant="shown.length > 0 ? `${id}-${activeIndex}` : undefined"
        autocomplete="off"
        spellcheck="false"
        @keydown="handleKey"
      />
    </label>

    <p v-if="chats.error" class="note problem" role="alert">{{ chats.error }}</p>

    <!-- Pressing the mouse here must not take the focus out of the search. -->
    <div :id="id" ref="list" class="list" role="listbox" aria-label="Subagents" @mousedown.prevent>
      <template v-for="({ subagent, group }, i) in shown" :key="subagent.id">
        <p v-if="group !== shown[i - 1]?.group" class="group" role="presentation">{{ group }}</p>
        <div
          :id="`${id}-${i}`"
          class="entry"
          :class="{ active: i === activeIndex }"
          role="option"
          :aria-selected="i === activeIndex"
          :title="subagent.task"
          @mousemove="activeId = subagent.id"
          @click="chats.showSubagent(chat, subagent.id)"
        >
          <AgentLogo class="logo" :agent="subagent.provider ?? chat.setup.agent" :size="16" />
          <span class="title">{{ subagent.task }}</span>
          <span class="age">{{ setupOf(subagent) }}</span>
          <BrailleLoader v-if="group === 'Working'" rhythm="swim" />
          <span v-else-if="subagent.status === 'failed'" class="age problem">Failed</span>
          <span class="age">{{ formatDuration(secondsOf([subagent], now)) }}</span>
          <IconButton
            small
            tabindex="-1"
            :icon="ACTIONS[group].icon"
            :label="`${ACTIONS[group].verb} “${subagent.task}”`"
            @click.stop="act(i)"
          />
        </div>
      </template>
      <p v-if="items.length === 0" class="note">This chat has no subagents yet.</p>
      <p v-else-if="shown.length === 0" class="note">No subagent matches “{{ query.trim() }}”.</p>
    </div>

    <footer class="footer">
      <span class="hint">Cleared ones leave the sidebar. Their work stays in the chat.</span>
      <button
        v-if="working.length > 1"
        type="button"
        class="back"
        @click="working.forEach((one) => chats.stopSubagent(chat.id, one))"
      >
        Stop all {{ working.length }}
      </button>
      <button v-if="finished.length > 0" type="button" class="back" @click="chats.clearSubagents(chat.id, finished)">
        Clear {{ finished.length }} finished
      </button>
      <span v-if="shown.length > 0" class="keys" aria-hidden="true">
        <span><kbd>↵</kbd> Open</span>
        <span v-if="!query"
          ><kbd>{{ shortcutLabel("⌫") }}</kbd> {{ ACTIONS[shown[activeIndex].group].verb }}</span
        >
      </span>
      <button type="button" class="back" @click="emit('close')"><kbd>esc</kbd> Back</button>
    </footer>
  </section>
</template>

<style scoped src="../../ui/list-page.css"></style>
<style scoped>
.entry {
  --control-size: 24px;
  --hit-target: 24px;
}

.group {
  margin: 0;
  padding: var(--space-4) var(--space-3) var(--space-1);
  color: var(--text-tertiary);
  font-size: 12px;
}

.group:first-child {
  padding-top: var(--space-2);
}

.logo {
  flex: none;
}

.age {
  flex: none;
}

.age.problem {
  color: var(--text-danger);
}
</style>
