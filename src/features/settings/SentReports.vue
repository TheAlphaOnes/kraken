<script setup lang="ts">
import { computed, shallowRef, useId } from "vue";
import { ChevronRight } from "reicon-vue";
import { clockTime } from "../../lib/age";
import { reportsApi, type Report } from "../../lib/reports-api";
import Button from "../../ui/Button.vue";
import SettingRow from "../../ui/SettingRow.vue";

/** Everything that KrakenCode tells its maker, to the letter, so that nobody has to take our word for it. */
const listId = useId();
const isOpen = shallowRef(false);
const isReading = shallowRef(false);
const problem = shallowRef("");
const canSend = shallowRef(true);
const reports = shallowRef<Report[]>([]);
const query = shallowRef("");

const counted = (count: number, name: string) => `${count} ${name}${count === 1 ? "" : "s"}`;

function wordsOf({ kind, body }: Report): string {
  if (kind === "crash") return `Crash: ${String(body.message)}`;
  if (kind === "performance") {
    const { minutes, memoryMb, freezes } = body as { minutes?: number; memoryMb?: number; freezes?: number };
    const facts = [minutes && counted(minutes, "minute"), `${Math.round(memoryMb ?? 0)} MB`];
    return `Performance: ${[...facts, counted(freezes ?? 0, "freeze")].filter(Boolean).join(", ")}`;
  }
  const events = body.events as { name: string; props?: { view?: string } }[];
  const words = events.map(({ name, props }) => (name === "app_open" ? "app opened" : `${props?.view ?? name} view`));
  return `Usage: ${words.join(", ")}`;
}

const rows = computed(() =>
  reports.value.map((report) => ({ ...report, words: wordsOf(report), text: JSON.stringify(report.body, null, 2) })),
);
const shown = computed(() => {
  const wanted = query.value.trim().toLowerCase();
  return rows.value.filter(({ words, text }) => `${words}\n${text}`.toLowerCase().includes(wanted));
});

const day = (time: number) => new Date(time).toLocaleDateString(undefined, { day: "numeric", month: "short" });

async function read() {
  isReading.value = true;
  problem.value = "";
  try {
    const { waiting, sent, canSend: can } = await reportsApi.read();
    canSend.value = can;
    reports.value = [...waiting, ...sent];
  } catch (reason) {
    problem.value = String(reason);
  } finally {
    isReading.value = false;
  }
}

function toggle() {
  isOpen.value = !isOpen.value;
  if (isOpen.value) void read();
}
</script>

<template>
  <SettingRow
    title="See what is sent"
    description="The last 500 reports, word for word, and those that still wait. This list stays on your computer."
  >
    <Button :aria-expanded="isOpen" :aria-controls="listId" @click="toggle">{{ isOpen ? "Hide" : "Show" }}</Button>
  </SettingRow>
  <div v-if="isOpen" :id="listId" class="reports">
    <div class="tools">
      <input
        v-model="query"
        class="search"
        type="search"
        placeholder="Search the reports"
        aria-label="Search the reports"
        spellcheck="false"
      />
      <Button :disabled="isReading" @click="read">{{ isReading ? "Reading…" : "Refresh" }}</Button>
    </div>
    <p v-if="problem" class="note problem" role="alert">{{ problem }}</p>
    <p v-else-if="isReading && rows.length === 0" class="note" role="status">Reading the reports…</p>
    <p v-else-if="!canSend" class="note">This build sends nothing, because it knows no website.</p>
    <p v-else-if="rows.length === 0" class="note">
      Nothing here yet. Reports from before this list existed are not in it.
    </p>
    <p v-else-if="shown.length === 0" class="note">No report has these words.</p>
    <ul v-else class="list">
      <li v-for="(report, i) in shown" :key="`${report.at}-${i}`">
        <details>
          <summary class="summary">
            <ChevronRight class="chevron" :size="12" aria-hidden="true" />
            <span class="words">{{ report.words }}</span>
            <span class="time">{{ report.at ? `${day(report.at)}, ${clockTime(report.at)}` : "Waits" }}</span>
          </summary>
          <p class="note">{{ report.withAccount ? "Sent with your account." : "Sent without an account." }}</p>
          <pre class="body">{{ report.text }}</pre>
        </details>
      </li>
    </ul>
  </div>
</template>

<style scoped>
.reports {
  padding-bottom: var(--space-3);
}

.tools {
  display: flex;
  gap: var(--space-2);
}

.search {
  flex: 1;
  min-width: 0;
  height: var(--control-size);
  padding: 0 var(--space-3);
  border: 1px solid var(--border-default);
  border-radius: var(--radius-medium);
  background: none;
  color: var(--text-primary);
  font: inherit;
  font-size: var(--text-small);
}

.list {
  max-height: 360px;
  margin: var(--space-2) 0 0;
  padding: 0;
  overflow-y: auto;
  list-style: none;
}

.summary {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  min-height: 32px;
  border-radius: var(--radius-small);
  color: var(--text-secondary);
  font-size: var(--text-small);
  list-style: none;
}

.summary::-webkit-details-marker {
  display: none;
}

.summary:hover {
  color: var(--text-primary);
}

.chevron {
  flex: none;
  transition: transform var(--duration-fast) var(--ease-out);
}

details[open] .chevron {
  transform: rotate(90deg);
}

.words {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.time {
  flex: none;
  color: var(--text-tertiary);
  font-size: 12px;
  font-variant-numeric: tabular-nums;
}

.note {
  margin: var(--space-2) 0 0;
  color: var(--text-tertiary);
  font-size: 12px;
}

details .note {
  margin: 0 0 0 20px;
}

.problem {
  color: var(--text-danger);
}

.body {
  margin: var(--space-1) 0 var(--space-2) 20px;
  color: var(--text-secondary);
  font-family: var(--font-mono);
  font-size: 12px;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  user-select: text;
}
</style>
