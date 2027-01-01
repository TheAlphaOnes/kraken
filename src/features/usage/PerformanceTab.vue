<script setup lang="ts">
import { storeToRefs } from "pinia";
import { computed, onScopeDispose, shallowRef, watch } from "vue";
import { ChevronRight } from "reicon-vue";
import { clockTime } from "../../lib/age";
import Button from "../../ui/Button.vue";
import ChoiceGroup from "../../ui/ChoiceGroup.vue";
import ConfirmDialog from "../../ui/ConfirmDialog.vue";
import AgentLogo from "../chat/AgentLogo.vue";
import { useChatsStore } from "../chat/chats-store";
import PerformanceChart from "./PerformanceChart.vue";
import { memorySize, PARTS, percent, seconds, usePerformanceStore } from "./performance-store";

const emit = defineEmits<{ chat: [id: string] }>();

const RANGES = [
  { value: "1", label: "Hour" },
  { value: "24", label: "Day" },
  { value: "168", label: "Week" },
  { value: "720", label: "30 days" },
] as const;
const RANGE_WORDS = { 1: "Last hour", 24: "Last day", 168: "Last week", 720: "Last 30 days" };

/** As often as a person can follow the numbers. */
const LOOK_AGAIN = 2000;
/** The history gets a new minute each minute. */
const LOAD_AGAIN = 60_000;
const COPIED_TIME = 1600;

const range = shallowRef<(typeof RANGES)[number]["value"]>("24");
const hours = computed(() => Number(range.value));
const active = shallowRef<number | null>(null);

const performance = usePerformanceStore();
const { now, history, problem } = storeToRefs(performance);
const chats = useChatsStore();

watch(hours, (hours) => void performance.load(hours), { immediate: true });
void performance.look();
const looking = window.setInterval(() => void performance.look(), LOOK_AGAIN);
const loading = window.setInterval(() => void performance.load(hours.value), LOAD_AGAIN);

const memory = computed(() => PARTS.reduce((sum, { id }) => sum + (now.value?.[id].memory ?? 0), 0));
const cpu = computed(() => PARTS.reduce((sum, { id }) => sum + (now.value?.[id].cpu ?? 0), 0));

/** Each agent with its chat, the largest first. */
const agents = computed(() =>
  (now.value?.eachAgent ?? [])
    .map((need) => {
      const known = chats.chatOfSession(need.session);
      return { ...need, chat: known?.chat, canSleep: need.subagent === null && known?.canSleep === true };
    })
    .sort((a, b) => b.memory - a.memory),
);

const total = computed(() => history.value?.total);
const facts = computed(() => {
  if (!total.value) return [];
  const { memory, peak, cpu, freezes, longest, start } = total.value;
  return [
    { name: "Average memory", value: memorySize(memory) },
    { name: "Most memory", value: memorySize(peak) },
    { name: "Processor", value: percent(cpu), hint: "On average, of the whole processor" },
    {
      name: "Freezes",
      value: String(freezes),
      hint: freezes > 0 ? `The longest took ${seconds(longest)}` : "The window always answered at once",
    },
    { name: "Start", value: start === null ? "–" : seconds(start), hint: "Until the window shows" },
  ];
});

const copied = shallowRef<"" | "Copied" | "Could not copy">("");
let copying: number | undefined;

async function copyReport() {
  window.clearTimeout(copying);
  copied.value = await navigator.clipboard.writeText(performance.report(RANGE_WORDS[range.value])).then(
    () => "Copied" as const,
    () => "Could not copy" as const,
  );
  copying = window.setTimeout(() => (copied.value = ""), COPIED_TIME);
}

const isForgetting = shallowRef(false);

function forget() {
  isForgetting.value = false;
  void performance.forget(hours.value);
}

onScopeDispose(() => {
  window.clearInterval(looking);
  window.clearInterval(loading);
  window.clearTimeout(copying);
});
</script>

<template>
  <div class="scroll">
    <div class="page">
      <p v-if="problem" class="problem" role="alert">{{ problem }}</p>

      <p v-if="!now && !problem" class="note" role="status"><span data-progress>Measuring…</span></p>
      <section v-if="now" class="now" aria-label="Now">
        <div class="summary">
          <p class="total">
            {{ memorySize(memory) }}
            <span class="unit">of memory now, this computer has {{ memorySize(now.machineMemory) }}</span>
          </p>
          <p class="processor">
            {{ percent(cpu) }}
            <span class="unit">of the processor</span>
          </p>
        </div>

        <div class="share" aria-hidden="true">
          <span
            v-for="part in PARTS"
            :key="part.id"
            class="piece"
            data-progress
            :style="{ flexGrow: now[part.id].memory / (memory || 1), background: part.color }"
          />
        </div>

        <div>
          <component
            :is="part.id === 'agents' && agents.length > 0 ? 'details' : 'div'"
            v-for="part in PARTS"
            :key="part.id"
            class="part"
          >
            <component
              :is="part.id === 'agents' && agents.length > 0 ? 'summary' : 'div'"
              class="row"
              :title="part.hint"
            >
              <span class="swatch" :style="{ background: part.color }" aria-hidden="true" />
              <span class="part-name">{{ part.name }}</span>
              <template v-if="part.id === 'agents' && agents.length > 0">
                <span class="count">{{ agents.length }}</span>
                <ChevronRight class="chevron" :size="14" aria-hidden="true" />
              </template>
              <span class="busy">{{ percent(now[part.id].cpu) }}</span>
              <span class="size">{{ memorySize(now[part.id].memory) }}</span>
            </component>
            <ul v-if="part.id === 'agents' && agents.length > 0" class="agents">
              <li v-for="agent in agents" :key="`${agent.session}-${agent.subagent}-${agent.chat?.id}`" class="agent">
                <AgentLogo v-if="agent.chat && !agent.subagent" :agent="agent.chat.setup.agent" :size="14" />
                <button v-if="agent.chat" type="button" class="chat" @click="emit('chat', agent.chat.id)">
                  {{ agent.subagent ? `${agent.subagent}, subagent of ` : "" }}{{ agent.chat.title || "New chat" }}
                </button>
                <span v-else class="chat">{{ agent.subagent ?? "An agent" }}</span>
                <button
                  v-if="agent.canSleep && agent.chat"
                  type="button"
                  class="sleep"
                  title="Ends its program. The next message goes on in the same session."
                  @click="chats.sleepNow(agent.chat.id)"
                >
                  Put to sleep
                </button>
                <span class="busy">{{ percent(agent.cpu) }}</span>
                <span class="size">{{ memorySize(agent.memory) }}</span>
              </li>
            </ul>
          </component>
        </div>
        <p v-if="now.missesWindow" class="note">
          This is a development run, where the system does not tell which window is ours. So the window is not counted.
        </p>
      </section>

      <section v-if="history" class="history" aria-labelledby="history-title">
        <div class="history-head">
          <h2 id="history-title" class="section-title">History</h2>
          <ChoiceGroup v-model="range" :options="RANGES" label="Time range" />
        </div>
        <template v-if="total && total.minutes > 0">
          <dl class="facts">
            <div v-for="fact in facts" :key="fact.name" :title="fact.hint">
              <dt>{{ fact.name }}</dt>
              <dd>{{ fact.value }}</dd>
            </div>
          </dl>
          <div class="charts">
            <PerformanceChart v-model:active="active" :points="history.points" :step="history.step" measure="memory" />
            <div>
              <PerformanceChart v-model:active="active" :points="history.points" :step="history.step" measure="cpu" />
              <p class="dates" aria-hidden="true">
                <span>{{ clockTime(history.points[0].start) }}</span>
                <span>Now</span>
              </p>
            </div>
          </div>
          <table v-if="history.versions.length > 1" class="versions">
            <thead>
              <tr>
                <th scope="col">Version</th>
                <th scope="col">KrakenCode</th>
                <th scope="col">With all</th>
                <th scope="col">Processor</th>
                <th scope="col">Freezes</th>
                <th scope="col">Start</th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="one in history.versions" :key="one.version">
                <th scope="row">{{ one.version }}</th>
                <td>{{ memorySize(one.app) }}</td>
                <td>{{ memorySize(one.memory) }}</td>
                <td>{{ percent(one.cpu) }}</td>
                <td>{{ one.freezes }}</td>
                <td>{{ one.start === null ? "–" : seconds(one.start) }}</td>
              </tr>
            </tbody>
          </table>
        </template>
        <p v-else class="note">Nothing was measured in this time. The first minute shows soon.</p>

        <div class="end">
          <p class="note">
            Measured while KrakenCode is open and kept for 30 days, only on this computer. Nothing is sent. To help us
            make it faster, paste the report into an issue. It names no chat and no project.
          </p>
          <div class="buttons">
            <Button :disabled="!now" @click="copyReport">
              <span aria-live="polite">{{ copied || "Copy report" }}</span>
            </Button>
            <Button @click="isForgetting = true">Delete history</Button>
          </div>
        </div>
      </section>
    </div>

    <ConfirmDialog
      v-if="isForgetting"
      title="Delete the performance history?"
      confirm-label="Delete history"
      is-danger
      @confirm="forget"
      @cancel="isForgetting = false"
    >
      The measurements of the last 30 days go. New ones begin at once.
    </ConfirmDialog>
  </div>
</template>

<style scoped>
.scroll {
  overflow-y: auto;
}

.page {
  display: grid;
  gap: var(--space-6);
  max-width: 720px;
  margin-inline: auto;
  padding: var(--space-6) var(--space-6) calc(var(--bottom-bar-clearance) + var(--space-4));
  font-size: var(--text-small);
}

.now,
.history {
  display: grid;
  gap: var(--space-4);
  min-width: 0;
}

.summary {
  display: flex;
  flex-wrap: wrap;
  align-items: end;
  justify-content: space-between;
  gap: var(--space-4) var(--space-6);
}

/* The numbers change all the time, and nothing beside them may move. */
.total,
.processor {
  margin: 0;
  font-weight: 600;
  font-variant-numeric: tabular-nums;
  letter-spacing: -0.03em;
  line-height: 1;
}

.total {
  font-size: 44px;
}

.processor {
  font-size: var(--text-title);
}

.unit {
  display: block;
  margin-top: var(--space-2);
  color: var(--text-secondary);
  font-size: var(--text-small);
  font-weight: 400;
  letter-spacing: 0;
}

.share {
  display: flex;
  gap: 2px;
  height: 8px;
  overflow: hidden;
  border-radius: 4px;
}

.piece {
  flex: 0 1 0;
  min-width: 2px;
}

.row {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  height: 36px;
  margin-inline: calc(-1 * var(--space-2));
  padding-inline: var(--space-2);
  border-radius: var(--radius-medium);
  list-style: none;
}

.row::-webkit-details-marker {
  display: none;
}

summary.row {
  transition: background-color var(--duration-fast) var(--ease-out);
}

summary.row:hover {
  background: var(--bg-hover);
}

.swatch {
  flex: none;
  width: 8px;
  height: 8px;
  margin-right: var(--space-1);
  border-radius: 2px;
}

.part-name {
  font-weight: 500;
}

.count {
  color: var(--text-tertiary);
}

.chevron {
  color: var(--text-tertiary);
  transition: transform var(--duration-fast) var(--ease-out);
}

.part[open] .chevron {
  transform: rotate(90deg);
}

.busy {
  flex: none;
  width: 44px;
  margin-left: auto;
  color: var(--text-tertiary);
  font-variant-numeric: tabular-nums;
  text-align: right;
}

.size {
  flex: none;
  width: 64px;
  font-weight: 500;
  font-variant-numeric: tabular-nums;
  text-align: right;
}

.agents {
  margin: 0 0 var(--space-2);
  padding: 0 0 0 20px;
  list-style: none;
}

.agent {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  height: 32px;
}

.agent .size {
  font-weight: 400;
}

.chat {
  min-width: 0;
  padding: 0;
  overflow: hidden;
  border: 0;
  background: none;
  color: var(--text-secondary);
  font: inherit;
  text-align: left;
  text-overflow: ellipsis;
  white-space: nowrap;
}

button.chat:hover {
  color: var(--text-primary);
}

.sleep {
  flex: none;
  margin-left: auto;
  padding: 0 var(--space-2);
  border: 0;
  border-radius: var(--radius-small);
  background: none;
  color: var(--text-secondary);
  font: inherit;
  line-height: 24px;
}

.sleep:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.sleep + .busy {
  margin-left: 0;
}

.history {
  padding-top: var(--space-6);
  border-top: 1px solid var(--border-default);
}

.history-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
}

.section-title {
  margin: 0;
  font-size: var(--text-small);
  font-weight: 600;
}

.facts {
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-4) var(--space-6);
  margin: 0;
}

.facts dt {
  color: var(--text-tertiary);
  font-size: 12px;
}

.facts dd {
  margin: 2px 0 0;
  font-size: var(--text-body);
  font-weight: 500;
  font-variant-numeric: tabular-nums;
}

.charts {
  display: grid;
  gap: var(--space-4);
}

.dates {
  display: flex;
  justify-content: space-between;
  margin: 0 52px 0 0;
  padding-top: var(--space-1);
  color: var(--text-tertiary);
  font-size: 11px;
}

.versions {
  width: 100%;
  border-collapse: collapse;
  table-layout: fixed;
  font-size: 12px;
  line-height: 26px;
}

.versions th,
.versions td {
  padding: 0;
  color: var(--text-secondary);
  font-weight: 400;
  font-variant-numeric: tabular-nums;
  text-align: right;
}

.versions thead th {
  color: var(--text-tertiary);
}

.versions th:first-child {
  text-align: left;
}

.end {
  display: grid;
  gap: var(--space-3);
}

.buttons {
  display: flex;
  gap: var(--space-2);
}

.note,
.problem {
  margin: 0;
}

.note {
  color: var(--text-tertiary);
  font-size: 12px;
  text-wrap: pretty;
}

.problem {
  color: var(--text-danger);
}
</style>
