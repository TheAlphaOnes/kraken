<script setup lang="ts">
import { computed, shallowRef } from "vue";
import { clockTime } from "../../lib/age";
import type { Point } from "./performance-api";
import { memorySize, PARTS, percent, seconds } from "./performance-store";

/** One measure over time. Two of them share the point that is read, so they stand below each other. */
const { points, step, measure } = defineProps<{
  points: readonly Point[];
  /** How long each point is, in milliseconds. */
  step: number;
  measure: "memory" | "cpu";
}>();
const active = defineModel<number | null>("active", { required: true });

const label = computed(() => (measure === "memory" ? "Memory" : "Processor"));
const write = (value: number) => (measure === "memory" ? memorySize(value) : percent(value));
const sumOf = (point: Point) => point[measure].reduce((total, part) => total + part, 0);

/** A round number above the highest point. */
const top = computed(() => {
  const isMemory = measure === "memory";
  const highest = Math.max(isMemory ? 256 * 1024 ** 2 : 4, ...points.map(sumOf));
  // Memory is counted in twos, so that its lines stand at whole numbers.
  const base = isMemory ? 2 : 10;
  const power = base ** Math.floor(Math.log(highest) / Math.log(base));
  return ((isMemory ? [1, 1.5, 2] : [1, 2, 4, 5]).find((step) => step * power >= highest) ?? base) * power;
});

/** The other chart only marks the same moment. */
const isRead = shallowRef(false);
const shown = computed(() => {
  const i = isRead.value ? active.value : null;
  const point = i === null ? undefined : points[i];
  if (i === null || !point) return null;
  return { point, total: sumOf(point), place: (i + 0.5) / points.length };
});

const time = (start: number) => `${clockTime(start)} to ${clockTime(start + step)}`;

function read() {
  isRead.value = true;
  active.value ??= points.length - 1;
}

function leave() {
  isRead.value = false;
  active.value = null;
}

function handleKey(event: KeyboardEvent) {
  const { length } = points;
  const steps: Record<string, number> = { ArrowLeft: -1, ArrowRight: 1, Home: -length, End: length };
  const move = steps[event.key];
  if (move === undefined) return;
  event.preventDefault();
  active.value = Math.min(length - 1, Math.max(0, (active.value ?? length - 1) + move));
}
</script>

<template>
  <figure class="chart">
    <figcaption class="name">{{ label }}</figcaption>
    <div
      class="plot"
      :class="measure"
      tabindex="0"
      role="group"
      :aria-label="`${label} over time. Use the arrow keys to read each point.`"
      @pointerenter="isRead = true"
      @pointerleave="leave"
      @focus="read"
      @blur="leave"
      @keydown="handleKey"
    >
      <span v-for="part in [1, 0.5]" :key="part" class="line" :style="{ bottom: `${part * 100}%` }" aria-hidden="true">
        <span class="tick">{{ write(top * part) }}</span>
      </span>
      <div class="points" aria-hidden="true">
        <div
          v-for="(point, i) in points"
          :key="point.start"
          class="point"
          :class="{ active: i === active }"
          @pointerenter="active = i"
        >
          <template v-if="point.minutes > 0">
            <span
              v-for="(part, k) in PARTS"
              :key="part.id"
              class="bar"
              :style="{ height: `${(point[measure][k] / top) * 100}%`, background: part.color }"
            />
          </template>
          <span v-if="measure === 'memory' && point.freezes > 0" class="freeze" />
        </div>
      </div>
      <div
        v-if="shown"
        class="readout"
        role="status"
        :style="{ left: `${shown.place * 100}%`, transform: `translateX(${-shown.place * 100}%)` }"
      >
        <p class="when">{{ time(shown.point.start) }}</p>
        <p v-if="shown.point.minutes === 0" class="none">KrakenCode was closed</p>
        <template v-else>
          <p class="amount">{{ write(shown.total) }}</p>
          <p v-for="(part, k) in PARTS" :key="part.id" class="entry">
            <span class="key" :style="{ background: part.color }" aria-hidden="true" />
            {{ part.name }}
            <span class="entry-amount">{{ write(shown.point[measure][k]) }}</span>
          </p>
          <template v-if="measure === 'memory'">
            <p class="entry extra">
              Agents at once <span class="entry-amount">{{ shown.point.agents }}</span>
            </p>
            <p v-if="shown.point.freezes > 0" class="entry">
              <span class="key frozen" aria-hidden="true" />
              Freezes
              <span class="entry-amount">{{ shown.point.freezes }}, up to {{ seconds(shown.point.longest) }}</span>
            </p>
          </template>
        </template>
      </div>
    </div>
  </figure>
</template>

<style scoped>
.chart {
  margin: 0;
}

.name {
  padding-bottom: var(--space-2);
  color: var(--text-secondary);
  font-size: 12px;
}

.plot {
  position: relative;
  height: 140px;
  border-bottom: 1px solid var(--border-default);
  border-radius: 2px;
}

.plot.cpu {
  height: 72px;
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
.points {
  position: absolute;
  inset: 0 52px 0 0;
  display: flex;
}

.point {
  position: relative;
  display: flex;
  flex: 1;
  flex-direction: column-reverse;
  gap: 1px;
  min-width: 0;
  padding-inline: 1px;
}

.point.active {
  background: var(--bg-hover);
}

.bar {
  flex: none;
  width: 100%;
}

.bar:nth-child(4) {
  border-radius: 2px 2px 0 0;
}

/* Below the line, so that it never hides a bar. */
.freeze {
  position: absolute;
  bottom: -9px;
  left: 50%;
  width: 5px;
  height: 5px;
  border-radius: 50%;
  background: var(--text-danger);
  transform: translateX(-50%);
}

.readout {
  position: absolute;
  bottom: calc(100% + var(--space-2));
  z-index: 1;
  min-width: 190px;
  padding: var(--space-2) var(--space-3);
  border-radius: var(--radius-medium);
  background: var(--bg-raised);
  box-shadow: var(--shadow-overlay);
  font-size: 12px;
  line-height: 18px;
  white-space: nowrap;
  pointer-events: none;
}

.readout p {
  margin: 0;
}

.when,
.none {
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

.extra {
  padding-left: var(--space-4);
}

.entry-amount {
  margin-left: auto;
  padding-left: var(--space-4);
  color: var(--text-primary);
  font-variant-numeric: tabular-nums;
}

.key {
  width: 8px;
  height: 2px;
  border-radius: 1px;
}

.key.frozen {
  width: 5px;
  height: 5px;
  margin-inline: 1.5px;
  border-radius: 50%;
  background: var(--text-danger);
}
</style>
