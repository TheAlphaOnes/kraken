<script setup lang="ts">
import { storeToRefs } from "pinia";
import { computed, shallowRef, watch } from "vue";
import { ChevronRight } from "reicon-vue";
import { tokenCount } from "../../lib/token-count";
import ChoiceGroup from "../../ui/ChoiceGroup.vue";
import AgentLogo from "../chat/AgentLogo.vue";
import { useAgentsStore } from "../chat/agents/agents-store";
import { useLimitsStore } from "../chat/agents/limits-store";
import LimitMeter from "../chat/LimitMeter.vue";
import OpenProject from "../project/OpenProject.vue";
import { useProjectStore } from "../project/project-store";
import { chartColor } from "./chart-color";
import UsageChart from "./UsageChart.vue";
import { sum, useUsageStore } from "./usage-store";

const RANGES = [
  { value: "7", label: "7 days" },
  { value: "30", label: "30 days" },
  { value: "90", label: "90 days" },
  { value: "all", label: "All time" },
] as const;

const range = shallowRef<(typeof RANGES)[number]["value"]>("30");

const { openPath } = storeToRefs(useProjectStore());
const agents = useAgentsStore();
const limits = useLimitsStore();
const usage = useUsageStore();
const { history, total, isLoading } = storeToRefs(usage);

watch(
  [range, openPath, () => agents.kept],
  () => {
    void usage.load(range.value === "all" ? "all" : Number(range.value));
    for (const agent of agents.kept) void limits.load(agent);
  },
  { immediate: true },
);

/** The agents with limits, and those whose limits could not be read. */
const limited = computed(() =>
  agents.kept
    .map((agent) => ({
      agent,
      plan: limits.known[agent.id]?.limits?.plan,
      windows: limits.windowsOf(agent),
      error: limits.known[agent.id]?.error,
    }))
    .filter(({ windows, error }) => windows.length > 0 || error),
);
const silent = computed(() =>
  agents.kept.filter(({ id }) => limits.known[id]?.limits === null).map(({ name }) => name),
);
const isAskingLimits = computed(() => agents.kept.some(({ id }) => limits.known[id]?.isLoading));

const kinds = computed(() => [
  { name: "New input", tokens: total.value.input, hint: "Read for the first time" },
  { name: "From cache", tokens: total.value.cached, hint: "Read again, for a small part of the price" },
  { name: "Output", tokens: total.value.output, hint: "Written by the models, with their thinking" },
]);

/** From the first bar that has something. */
const span = computed(() => {
  if (!history.value) return "";
  const { days, step, agents: used } = history.value;
  if (step === 1) return `in ${days.length} days`;
  const first = days.find((_, i) => used.some((entry) => entry.days[i] > 0)) ?? days[0];
  return `since ${new Date(first.start).toLocaleDateString([], { month: "long", year: "numeric" })}`;
});

function share(tokens: number): string {
  const percent = (tokens / sum(total.value)) * 100;
  return percent < 1 ? "<1%" : `${Math.round(percent)}%`;
}
</script>

<template>
  <OpenProject v-if="!openPath" />
  <div v-else class="scroll" data-glide="center">
    <div class="page">
      <header class="header">
        <h1 class="heading">Usage</h1>
        <ChoiceGroup v-model="range" :options="RANGES" label="Time range" />
      </header>

      <p v-if="!history" class="note" role="status">
        <span class="waiting" data-progress>Counting the tokens of your agents…</span>
      </p>
      <div v-else class="tokens" :class="{ refreshing: isLoading }" :aria-busy="isLoading">
        <p v-for="error in history.errors" :key="error" class="problem" role="alert">{{ error }}</p>

        <template v-if="history.agents.length > 0">
          <div class="summary">
            <p class="total">
              {{ tokenCount(sum(total)) }}
              <span class="unit">tokens {{ span }}</span>
            </p>
            <dl class="kinds">
              <div v-for="kind in kinds" :key="kind.name" :title="kind.hint">
                <dt>{{ kind.name }}</dt>
                <dd>{{ tokenCount(kind.tokens) }}</dd>
              </div>
            </dl>
          </div>

          <UsageChart :days="history.days" :step="history.step" :agents="history.agents" />

          <div class="agents">
            <details v-for="entry in history.agents" :key="entry.agent.id" class="agent">
              <summary class="agent-row">
                <span class="swatch" :style="{ background: chartColor(entry.agent.id) }" aria-hidden="true" />
                <AgentLogo :agent="entry.agent.id" :size="16" />
                <span class="agent-name">{{ entry.agent.name }}</span>
                <ChevronRight class="chevron" :size="14" aria-hidden="true" />
                <span class="share">{{ share(sum(entry)) }}</span>
                <span class="amount">{{ tokenCount(sum(entry)) }}</span>
              </summary>
              <table class="models">
                <thead>
                  <tr>
                    <th scope="col">Model</th>
                    <th scope="col">New input</th>
                    <th scope="col">From cache</th>
                    <th scope="col">Output</th>
                    <th scope="col">Total</th>
                  </tr>
                </thead>
                <tbody>
                  <tr v-for="model in entry.models" :key="model.name">
                    <th scope="row" :title="model.name">{{ model.name }}</th>
                    <td>{{ tokenCount(model.input) }}</td>
                    <td>{{ tokenCount(model.cached) }}</td>
                    <td>{{ tokenCount(model.output) }}</td>
                    <td>{{ tokenCount(sum(model)) }}</td>
                  </tr>
                </tbody>
              </table>
            </details>
          </div>
        </template>
        <p v-else-if="history.errors.length === 0" class="note">No agent was used in this time.</p>

        <p class="note">
          Counted from the history that the agents keep on this computer, also of work outside KrakenCode. Old history
          that an agent deleted is missing.
          <template v-if="history.silent.length > 0">
            There are no counts from {{ history.silent.join(", ") }}.
          </template>
        </p>
      </div>

      <section class="limits" aria-labelledby="limits-title">
        <h2 id="limits-title" class="section-title">Limits</h2>
        <div v-for="{ agent, plan, windows, error } in limited" :key="agent.id" class="limited">
          <p class="limited-agent">
            <AgentLogo :agent="agent.id" :size="16" />
            {{ agent.name }}
            <span v-if="plan" class="plan">{{ plan }}</span>
          </p>
          <div class="windows">
            <LimitMeter v-for="window in windows" :key="window.id" :window="window" />
            <p v-if="error" class="problem">{{ error }}</p>
          </div>
        </div>
        <p v-if="isAskingLimits && limited.length === 0" class="note" role="status">
          <span class="waiting" data-progress>Asking your agents…</span>
        </p>
        <p v-else-if="silent.length > 0" class="note">No limits are known for {{ silent.join(", ") }}.</p>
      </section>
    </div>
  </div>
</template>

<style scoped>
.scroll {
  height: 100%;
  container: usage / inline-size;
  overflow-y: auto;
}

.page {
  max-width: 720px;
  margin-inline: auto;
  padding: var(--space-6) var(--space-6) calc(var(--bottom-bar-clearance) + var(--space-4));
  font-size: var(--text-small);
}

.header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding-bottom: var(--space-6);
}

.heading {
  margin: 0;
  font-size: 20px;
  font-weight: 600;
  letter-spacing: -0.02em;
}

.tokens {
  display: grid;
  gap: var(--space-6);
  transition: opacity var(--duration-fast) var(--ease-out);
}

.refreshing {
  opacity: 0.5;
}

.summary {
  display: flex;
  flex-wrap: wrap;
  align-items: end;
  justify-content: space-between;
  gap: var(--space-4) var(--space-6);
  padding-bottom: var(--space-4);
}

.total {
  margin: 0;
  font-size: 44px;
  font-weight: 600;
  letter-spacing: -0.03em;
  line-height: 1;
}

.unit {
  display: block;
  margin-top: var(--space-2);
  color: var(--text-secondary);
  font-size: var(--text-small);
  font-weight: 400;
  letter-spacing: 0;
}

.kinds {
  display: flex;
  gap: var(--space-6);
  margin: 0;
}

.kinds dt {
  color: var(--text-tertiary);
  font-size: 12px;
}

.kinds dd {
  margin: 2px 0 0;
  font-size: var(--text-body);
  font-weight: 500;
}

.agent-row {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  height: 40px;
  margin-inline: calc(-1 * var(--space-2));
  padding-inline: var(--space-2);
  border-radius: var(--radius-medium);
  list-style: none;
  transition: background-color var(--duration-fast) var(--ease-out);
}

.agent-row::-webkit-details-marker {
  display: none;
}

.agent-row:hover {
  background: var(--bg-hover);
}

.swatch {
  flex: none;
  width: 8px;
  height: 8px;
  margin-right: var(--space-1);
  border-radius: 2px;
}

.agent-name {
  font-weight: 500;
}

.chevron {
  color: var(--text-tertiary);
  transition: transform var(--duration-fast) var(--ease-out);
}

.agent[open] .chevron {
  transform: rotate(90deg);
}

.share {
  margin-left: auto;
  color: var(--text-tertiary);
  font-variant-numeric: tabular-nums;
}

.amount {
  min-width: 64px;
  font-weight: 500;
  font-variant-numeric: tabular-nums;
  text-align: right;
}

/* Under the name of the agent. */
.models {
  width: calc(100% - 20px);
  margin: 0 0 var(--space-3) 20px;
  border-collapse: collapse;
  table-layout: fixed;
  font-size: 12px;
  line-height: 26px;
}

.models th,
.models td {
  padding: 0;
  overflow: hidden;
  color: var(--text-secondary);
  font-weight: 400;
  font-variant-numeric: tabular-nums;
  text-align: right;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.models thead th {
  color: var(--text-tertiary);
}

.models th:first-child {
  width: 36%;
  text-align: left;
}

.models td:last-child {
  color: var(--text-primary);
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

.limits {
  display: grid;
  gap: var(--space-6);
  margin-top: var(--space-6);
  padding-top: var(--space-6);
  border-top: 1px solid var(--border-default);
}

.section-title {
  margin: 0;
  font-size: var(--text-small);
  font-weight: 600;
}

.limited {
  display: grid;
  grid-template-columns: 176px minmax(0, 1fr);
}

.limited-agent {
  display: flex;
  align-items: center;
  align-self: start;
  gap: var(--space-2);
  margin: 0;
}

.plan {
  color: var(--text-tertiary);
}

.plan::first-letter {
  text-transform: uppercase;
}

.windows {
  display: grid;
  gap: var(--space-4);
}

@media (prefers-reduced-motion: no-preference) {
  .waiting {
    animation: wait 1.6s ease-in-out infinite alternate;
  }
}

@keyframes wait {
  to {
    opacity: 0.5;
  }
}

@container usage (max-width: 560px) {
  .limited {
    grid-template-columns: minmax(0, 1fr);
    gap: var(--space-3);
  }
}
</style>
