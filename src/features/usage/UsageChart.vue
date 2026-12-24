<script setup lang="ts">
import { computed, shallowRef } from "vue";
import { tokenCount } from "../../lib/token-count";
import type { Day } from "../chat/agents/api";
import { chartColor } from "./chart-color";
import type { AgentUsage } from "./usage-store";

/** `step`: how many days each bar has. */
const { days, step, agents } = defineProps<{ days: Day[]; step: number; agents: AgentUsage[] }>();

const active = shallowRef<number | null>(null);

const totals = computed(() => days.map((_, i) => agents.reduce((total, usage) => total + usage.days[i], 0)));

/** A round number above the highest day: 1, 2, 4, 5 or 10 times a power of ten. */
const top = computed(() => {
  const highest = Math.max(1, ...totals.value);
  const power = 10 ** Math.floor(Math.log10(highest));
  return ([1, 2, 4, 5].find((step) => step * power >= highest) ?? 10) * power;
});

const dayLabel = ({ start }: Day, options: Intl.DateTimeFormatOptions = {}) =>
  new Date(start).toLocaleDateString([], { month: "short", day: "numeric", ...options });

/** With the last day too, when a bar has several. */
function barLabel(day: Day): string {
  if (step === 1) return dayLabel(day, { weekday: "short" });
  const last = new Date(day.start);
  last.setDate(last.getDate() + step - 1);
  return `${dayLabel(day)} to ${dayLabel({ ...day, start: last.getTime() }, { year: "numeric" })}`;
}

const shown = computed(() => {
  const i = active.value;
  if (i === null || !days[i]) return null;
  return {
    date: barLabel(days[i]),
    total: totals.value[i],
    agents: agents
      .filter((usage) => usage.days[i] > 0)
      .map(({ agent, days: tokens }) => ({ agent, tokens: tokens[i] })),
    /** Where the day is, from 0 to 1. The readout moves along without leaving the chart. */
    place: (i + 0.5) / days.length,
  };
});

function handleKey(event: KeyboardEvent) {
  const steps: Record<string, number> = { ArrowLeft: -1, ArrowRight: 1, Home: -days.length, End: days.length };
  const move = steps[event.key];
  if (move === undefined) return;
  event.preventDefault();
  active.value = Math.min(days.length - 1, Math.max(0, (active.value ?? days.length - 1) + move));
}
</script>

<template>
  <figure class="chart">
    <div
      class="plot"
      tabindex="0"
      role="group"
      :aria-label="`Tokens per ${step === 1 ? 'day' : 'week'}. Use the arrow keys to read each one.`"
      @pointerleave="active = null"
      @focus="active ??= days.length - 1"
      @blur="active = null"
      @keydown="handleKey"
    >
      <span v-for="part in [1, 0.5]" :key="part" class="line" :style="{ bottom: `${part * 100}%` }" aria-hidden="true">
        <span class="tick">{{ tokenCount(top * part) }}</span>
      </span>
      <div class="days" :class="{ dense: days.length > 40 }" aria-hidden="true">
        <div
          v-for="(day, i) in days"
          :key="day.date"
          class="day"
          :class="{ active: i === active }"
          @pointerenter="active = i"
        >
          <template v-for="usage in agents" :key="usage.agent.id">
            <span
              v-if="usage.days[i] > 0"
              class="bar"
              :style="{ height: `${(usage.days[i] / top) * 100}%`, background: chartColor(usage.agent.id) }"
            />
          </template>
        </div>
      </div>
      <div
        v-if="shown"
        class="readout"
        role="status"
        :style="{ left: `${shown.place * 100}%`, transform: `translateX(${-shown.place * 100}%)` }"
      >
        <p class="date">{{ shown.date }}</p>
        <p class="amount">{{ tokenCount(shown.total) }} tokens</p>
        <p v-for="{ agent, tokens } in shown.agents" :key="agent.id" class="entry">
          <span class="key" :style="{ background: chartColor(agent.id) }" aria-hidden="true" />
          {{ agent.name }}
          <span class="entry-amount">{{ tokenCount(tokens) }}</span>
        </p>
      </div>
    </div>
    <figcaption class="dates" aria-hidden="true">
      <span>{{ dayLabel(days[0], step === 1 ? {} : { year: "numeric" }) }}</span>
      <span>Today</span>
    </figcaption>
  </figure>
</template>

<style scoped>
.chart {
  margin: 0;
}

.plot {
  position: relative;
  height: 180px;
  border-bottom: 1px solid var(--border-default);
  border-radius: 2px;
}

.line {
  position: absolute;
  inset-inline: 0;
  border-top: 1px solid var(--border-default);
}

.tick {
  position: absolute;
  right: 0;
  bottom: 2px;
  color: var(--text-tertiary);
  font-size: 11px;
  font-variant-numeric: tabular-nums;
}

/* The numbers of the lines stand at the right, beside the bars. */
.days {
  position: absolute;
  inset: 0 44px 0 0;
  display: flex;
}

.day {
  display: flex;
  flex: 1;
  flex-direction: column-reverse;
  align-items: center;
  gap: 2px;
  min-width: 0;
  padding-inline: 2px;
  border-radius: 4px 4px 0 0;
}

.dense .day {
  padding-inline: 1px;
}

.day.active {
  background: var(--bg-hover);
}

.bar {
  flex: none;
  width: 100%;
  max-width: 24px;
  min-height: 1px;
}

.bar:last-child {
  border-radius: 4px 4px 0 0;
}

.dense .bar:last-child {
  border-radius: 2px 2px 0 0;
}

.readout {
  position: absolute;
  bottom: calc(100% + var(--space-2));
  z-index: 1;
  min-width: 168px;
  padding: var(--space-2) var(--space-3);
  border: 1px solid var(--border-default);
  border-radius: var(--radius-medium);
  background: var(--bg-raised);
  box-shadow: var(--shadow-overlay);
  font-size: 12px;
  line-height: 18px;
  pointer-events: none;
}

.readout p {
  margin: 0;
}

.date {
  color: var(--text-tertiary);
}

.amount {
  font-size: var(--text-small);
  font-weight: 600;
}

.entry {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  color: var(--text-secondary);
}

.entry-amount {
  margin-left: auto;
  color: var(--text-primary);
  font-variant-numeric: tabular-nums;
}

.key {
  width: 8px;
  height: 2px;
  border-radius: 1px;
}

.dates {
  display: flex;
  justify-content: space-between;
  margin-right: 44px;
  padding-top: var(--space-1);
  color: var(--text-tertiary);
  font-size: 11px;
}
</style>
