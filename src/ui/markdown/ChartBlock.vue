<script setup lang="ts">
import { computed, onBeforeUnmount, shallowRef, useTemplateRef, watch } from "vue";
import { ChartBar, Grid } from "reicon-vue";
import CopyButton from "../CopyButton.vue";
import IconButton from "../IconButton.vue";
import { formatNumber, readChart, ticksOf, type Chart } from "./chart-data";
import CodeBlock from "./CodeBlock.vue";
import TableBlock from "./TableBlock.vue";

/** A chart that an agent wrote as data. What cannot be drawn is shown as code. */
const { code } = defineProps<{ code: string }>();

const read = computed((): { chart: Chart | null; problem: string } => {
  try {
    return { chart: readChart(code), problem: "" };
  } catch (reason) {
    return { chart: null, problem: (reason as Error).message };
  }
});
const chart = computed(() => read.value.chart);
const showsTable = shallowRef(false);
const colorOf = (i: number) => `var(--chart-${i + 1})`;
const say = (value: number | null) => (value === null ? "No value" : formatNumber(value, chart.value?.unit ?? ""));
/** For a spreadsheet. */
const asText = computed(() => {
  if (!chart.value) return code;
  const { x, series } = chart.value;
  const rows = x.map((label, i) => [label, ...series.map(({ values }) => values[i] ?? "")]);
  return [["", ...series.map(({ name }) => name)], ...rows].map((row) => row.join("\t")).join("\n");
});

const HEIGHT = 208;
const TOP = 10;
const BOTTOM = 24;
const RIGHT = 10;
/** About the width of one letter of the axes. */
const LETTER = 6.4;
const LONGEST_LABEL = 16;
const THICKEST = 24;
/** Between two bars that touch. */
const GAP = 2;

const plot = useTemplateRef<HTMLElement>("plot");
const width = shallowRef(640);
const watcher = new ResizeObserver(([entry]) => {
  // Nothing is measured while it is hidden.
  if (entry.contentRect.width > 0) width.value = Math.round(entry.contentRect.width);
});
watch(plot, (now, before) => {
  if (before) watcher.unobserve(before);
  if (now) watcher.observe(now);
});
onBeforeUnmount(() => watcher.disconnect());

const sumAt = ({ series }: Chart, i: number) => series.reduce((sum, { values }) => sum + (values[i] ?? 0), 0);

/** The end of a bar is round, and the end at the base line is square. */
function barPath(x: number, base: number, end: number, thick: number, isRound: boolean): string {
  const height = Math.abs(base - end);
  const radius = isRound ? Math.min(4, thick / 2, height) : 0;
  const way = end < base ? 1 : -1;
  return `M${x} ${base}V${end + way * radius}q0 ${-way * radius} ${radius} ${-way * radius}h${thick - 2 * radius}q${radius} 0 ${radius} ${way * radius}V${base}Z`;
}

const drawing = computed(() => {
  const now = chart.value;
  if (!now || now.type === "row") return null;
  const { x, series, isStacked, type } = now;
  const isBar = type === "bar";
  const values = isStacked
    ? x.map((_, i) => sumAt(now, i))
    : series.flatMap(({ values }) => values).filter((value) => value !== null);
  const ticks = ticksOf(Math.min(...values), Math.max(...values), isBar || type === "area");
  const [low, high] = [ticks[0], ticks[ticks.length - 1]];
  const y = (value: number) => TOP + ((high - value) / (high - low)) * (HEIGHT - TOP - BOTTOM);
  const labels = ticks.map((value) => ({ value, y: y(value), text: formatNumber(value, now.unit) }));
  const left = Math.ceil(Math.max(...labels.map(({ text }) => text.length)) * LETTER) + 10;
  const room = Math.max(40, width.value - left - RIGHT);
  const band = room / x.length;
  const place = (i: number) => left + band * (i + 0.5);
  const base = y(Math.min(Math.max(0, low), high));

  const short = x.map((label) => (label.length > LONGEST_LABEL ? `${label.slice(0, LONGEST_LABEL - 1)}…` : label));
  const every = Math.ceil((Math.max(...short.map(({ length }) => length)) * LETTER + 14) / band);
  const half = (i: number) => (short[i].length * LETTER) / 2;
  const names = short
    .map((text, i) => ({ text, x: Math.min(place(i), width.value - half(i)) }))
    .filter((_, i) => i % every === 0);

  const bars: { path: string; color: string; place: number }[] = [];
  const lines: { path: string; wash: string; color: string; dots: { x: number; y: number }[] }[] = [];
  if (isBar) {
    const beside = isStacked ? 1 : series.length;
    const thick = Math.max(1, Math.min(THICKEST, (band * 0.72 - GAP * (beside - 1)) / beside));
    x.forEach((_, i) => {
      const start = place(i) - (thick * beside + GAP * (beside - 1)) / 2;
      const last = Math.max(...series.map(({ values }, k) => (values[i] ? k : -1)));
      let below = 0;
      series.forEach(({ values }, k) => {
        const value = values[i];
        if (!value) return;
        const from = isStacked ? y(below) - (below > 0 ? GAP : 0) : base;
        const end = y(below + value);
        if (isStacked) below += value;
        const path = barPath(
          isStacked ? start : start + k * (thick + GAP),
          from,
          Math.min(end, isStacked ? from : end),
          thick,
          !isStacked || k === last,
        );
        bars.push({ path, color: colorOf(k), place: i });
      });
    });
  } else {
    series.forEach(({ values }, k) => {
      // A value that is missing leaves a hole, and is never a guess.
      const parts: { x: number; y: number }[][] = [[]];
      values.forEach((value, i) => {
        if (value === null) parts.push([]);
        else parts[parts.length - 1].push({ x: place(i), y: y(value) });
      });
      const drawn = parts.filter(({ length }) => length > 0);
      const walk = (points: { x: number; y: number }[]) => points.map((point) => `${point.x} ${point.y}`).join("L");
      const alone = drawn.filter(({ length }) => length === 1).map(([point]) => point);
      const end = drawn[drawn.length - 1]?.slice(-1) ?? [];
      lines.push({
        path: drawn.map((points) => `M${walk(points)}`).join(""),
        wash: type === "area" ? drawn.map((points) => `M${points[0].x} ${base}L${walk(points)}V${base}Z`).join("") : "",
        color: colorOf(k),
        dots: [...alone.filter((point) => point !== end[0]), ...end],
      });
    });
  }
  return { labels, names, bars, lines, left, band, place, y, isBar, base };
});

const rows = computed(() => {
  const now = chart.value;
  if (now?.type !== "row") return [];
  const totals = now.x.map((_, i) => sumAt(now, i));
  const most =
    (now.isStacked ? Math.max(...totals) : Math.max(...now.series.flatMap(({ values }) => values.map(Number)))) || 1;
  return now.x.map((name, i) => ({
    name,
    total: now.isStacked ? totals[i] : null,
    parts: now.series.map(({ name, values }, k) => ({
      name,
      value: values[i],
      color: colorOf(k),
      /** From 0 to 1, of the longest row. */
      share: (values[i] ?? 0) / most,
    })),
  }));
});

/** The place that the user points at, or chose with the arrow keys. */
const active = shallowRef<number | null>(null);
watch(
  () => code,
  () => (active.value = null),
);
const shown = computed(() => {
  const [i, now, drawn] = [active.value, chart.value, drawing.value];
  if (i === null || !now || !drawn) return null;
  const entries = now.series.map(({ name, values }, k) => ({ name, value: values[i], color: colorOf(k) }));
  return {
    label: now.x[i],
    x: drawn.place(i),
    entries,
    total: now.isStacked && entries.length > 1 ? sumAt(now, i) : null,
    dots: drawn.isBar
      ? []
      : entries.flatMap(({ value, color }) => (value === null ? [] : [{ y: drawn.y(value), color }])),
    /** From 0 to 1. The readout moves along without leaving the chart. */
    place: drawn.place(i) / width.value,
  };
});

function point(event: PointerEvent) {
  const [now, drawn] = [chart.value, drawing.value];
  if (!now || !drawn || !plot.value) return;
  const at = (event.clientX - plot.value.getBoundingClientRect().left - drawn.left) / drawn.band;
  active.value = Math.min(now.x.length - 1, Math.max(0, Math.floor(at)));
}

function handleKey(event: KeyboardEvent) {
  const { length } = chart.value!.x;
  const steps: Record<string, number> = { ArrowLeft: -1, ArrowRight: 1, Home: -length, End: length };
  const move = steps[event.key];
  if (move === undefined || event.altKey || event.metaKey || event.ctrlKey) return;
  event.preventDefault();
  active.value = Math.min(length - 1, Math.max(0, (active.value ?? length - 1) + move));
}
</script>

<template>
  <figure v-if="chart" class="chart">
    <figcaption class="head">
      <span class="title">{{ chart.title || "Chart" }}</span>
      <IconButton
        small
        :icon="showsTable ? ChartBar : Grid"
        :label="showsTable ? 'Show the chart' : 'Show the numbers'"
        @click="showsTable = !showsTable"
      />
      <CopyButton :text="asText" label="Copy the numbers" />
    </figcaption>

    <TableBlock v-if="showsTable">
      <thead>
        <tr>
          <th />
          <th v-for="(one, k) in chart.series" :key="k">{{ one.name }}</th>
        </tr>
      </thead>
      <tbody>
        <tr v-for="(label, i) in chart.x" :key="i">
          <td>{{ label }}</td>
          <td v-for="(one, k) in chart.series" :key="k">{{ say(one.values[i]) }}</td>
        </tr>
      </tbody>
    </TableBlock>

    <template v-else>
      <p v-if="chart.series.length > 1" class="legend">
        <span v-for="(one, k) in chart.series" :key="k" class="key">
          <span class="swatch" :class="chart.type" :style="{ background: colorOf(k) }" aria-hidden="true" />{{
            one.name
          }}
        </span>
      </p>

      <dl v-if="chart.type === 'row'" class="rows">
        <template v-for="(row, i) in rows" :key="i">
          <dt class="name" :title="row.name">{{ row.name }}</dt>
          <dd class="row" :class="{ stacked: chart.isStacked }">
            <span v-for="(part, k) in row.parts" :key="k" class="part" :style="{ '--share': part.share }">
              <span
                v-if="part.value"
                class="lying"
                :style="{ background: part.color }"
                :title="`${part.name}: ${say(part.value)}`"
              />
              <span v-if="row.total === null" class="value">{{ say(part.value) }}</span>
            </span>
            <span v-if="row.total !== null" class="value">{{ say(row.total) }}</span>
          </dd>
        </template>
      </dl>

      <div
        v-else-if="drawing"
        ref="plot"
        class="plot"
        tabindex="0"
        role="group"
        :aria-label="`${chart.title || 'Chart'}. Use the left and right arrow keys to read each value.`"
        @pointermove="point"
        @pointerleave="active = null"
        @focus="active ??= chart.x.length - 1"
        @blur="active = null"
        @keydown="handleKey"
      >
        <svg class="drawing" :width="width" :height="HEIGHT" aria-hidden="true">
          <g v-for="label in drawing.labels" :key="label.value">
            <line class="grid" :x1="drawing.left" :x2="width - RIGHT" :y1="label.y" :y2="label.y" />
            <text class="tick" :x="drawing.left - 8" :y="label.y + 4" text-anchor="end">{{ label.text }}</text>
          </g>
          <text
            v-for="name in drawing.names"
            :key="name.x"
            class="tick"
            :x="name.x"
            :y="HEIGHT - 5"
            text-anchor="middle"
          >
            {{ name.text }}
          </text>
          <line
            v-if="shown && !drawing.isBar"
            class="cross"
            :x1="shown.x"
            :x2="shown.x"
            :y1="TOP"
            :y2="HEIGHT - BOTTOM"
          />
          <path
            v-for="(bar, i) in drawing.bars"
            :key="i"
            class="bar"
            :class="{ dim: active !== null && active !== bar.place }"
            :d="bar.path"
            :fill="bar.color"
          />
          <g v-for="(line, i) in drawing.lines" :key="i">
            <path v-if="line.wash" :d="line.wash" :fill="line.color" opacity="0.1" />
            <path class="line" :d="line.path" :stroke="line.color" />
            <template v-if="!shown">
              <circle
                v-for="(dot, k) in line.dots"
                :key="k"
                class="dot"
                :cx="dot.x"
                :cy="dot.y"
                r="4"
                :fill="line.color"
              />
            </template>
          </g>
          <template v-if="shown">
            <circle
              v-for="(dot, i) in shown.dots"
              :key="i"
              class="dot"
              :cx="shown.x"
              :cy="dot.y"
              r="4"
              :fill="dot.color"
            />
          </template>
        </svg>
        <div
          v-if="shown"
          class="readout"
          role="status"
          :style="{ left: `${shown.place * 100}%`, transform: `translateX(${-shown.place * 100}%)` }"
        >
          <p class="label">{{ shown.label }}</p>
          <p v-for="(entry, i) in shown.entries" :key="i" class="entry">
            <span class="stroke" :style="{ background: entry.color }" aria-hidden="true" />
            <strong>{{ say(entry.value) }}</strong>
            <span v-if="shown.entries.length > 1">{{ entry.name }}</span>
          </p>
          <p v-if="shown.total !== null" class="entry">
            <strong>{{ say(shown.total) }}</strong> in all
          </p>
        </div>
      </div>
    </template>
  </figure>
  <CodeBlock v-else :code="code" language="chart" has-head :note="`Not drawn: ${read.problem}`" />
</template>

<style scoped>
.chart {
  margin: 0;
}

.head {
  display: flex;
  align-items: center;
  min-height: 28px;
  user-select: none;
  -webkit-user-select: none;
}

.title {
  flex: 1;
  min-width: 0;
  font-size: var(--text-small);
  font-weight: 600;
}

.legend {
  display: flex;
  flex-wrap: wrap;
  gap: 2px var(--space-4);
  margin: 0 0 var(--space-2);
  color: var(--text-secondary);
  font-size: 12px;
}

.key {
  display: flex;
  align-items: center;
  gap: 6px;
}

.swatch {
  width: 8px;
  height: 8px;
  border-radius: 2px;
}

.swatch.line {
  width: 12px;
  height: 2px;
  border-radius: 1px;
}

.plot {
  position: relative;
  min-width: 0;
  border-radius: var(--radius-small);
  user-select: none;
  -webkit-user-select: none;
}

/* The width follows the plot, and never holds it open. */
.drawing {
  display: block;
  max-width: 100%;
  overflow: visible;
}

.grid {
  stroke: var(--border-default);
}

.cross {
  stroke: var(--border-strong);
}

.tick {
  fill: var(--text-tertiary);
  font-size: 11px;
  font-variant-numeric: tabular-nums;
}

.line {
  fill: none;
  stroke-width: 2;
  stroke-linecap: round;
  stroke-linejoin: round;
}

.dot {
  stroke: var(--bg-root);
  stroke-width: 2;
}

.bar {
  transition: opacity var(--duration-fast) var(--ease-out);
}

.bar.dim {
  opacity: 0.45;
}

.readout {
  position: absolute;
  bottom: calc(100% - 4px);
  z-index: 1;
  min-width: 120px;
  max-width: 280px;
  padding: var(--space-2) var(--space-3);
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

.label {
  color: var(--text-tertiary);
}

.entry {
  display: flex;
  align-items: center;
  gap: 6px;
  color: var(--text-secondary);
}

.entry strong {
  color: var(--text-primary);
  font-weight: 600;
  font-variant-numeric: tabular-nums;
}

.stroke {
  flex: none;
  width: 10px;
  height: 2px;
  border-radius: 1px;
}

.rows {
  display: grid;
  grid-template-columns: fit-content(38%) minmax(0, 1fr);
  align-items: center;
  gap: var(--space-2) var(--space-3);
  margin: var(--space-1) 0 0;
  font-size: 12px;
}

.name {
  overflow: hidden;
  color: var(--text-secondary);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.row {
  display: grid;
  gap: 2px;
  min-width: 0;
  margin: 0;
}

.row.stacked {
  display: flex;
  align-items: center;
}

.part {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  min-width: 0;
}

/* The longest one leaves room for its number. */
.lying {
  flex: none;
  width: calc((100% - 80px) * var(--share));
  min-width: 2px;
  height: 14px;
}

.row:not(.stacked) .lying,
.stacked .part:nth-last-child(2) > .lying {
  border-radius: 0 4px 4px 0;
}

.stacked .part {
  width: calc((100% - 80px) * var(--share));
}

.stacked .lying {
  width: 100%;
}

.stacked .value {
  margin-left: var(--space-1);
}

.value {
  color: var(--text-primary);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}
</style>
