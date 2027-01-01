import { defineStore } from "pinia";
import { shallowRef } from "vue";
import { performanceApi, type PerformanceHistory, type PerformanceNow, type VersionSum } from "./performance-api";

/** In the order of `Parts`. A part keeps its color everywhere. */
export const PARTS = [
  { id: "app", name: "KrakenCode", hint: "The app, its window and the pages of the Web view", color: "var(--chart-1)" },
  { id: "agents", name: "Agents", hint: "With the tool servers that each one starts", color: "var(--chart-2)" },
  { id: "terminals", name: "Terminals", hint: "With the commands that agents run there", color: "var(--chart-3)" },
  { id: "others", name: "Helpers", hint: "Tool servers, browsers of agents, Git and others", color: "var(--chart-4)" },
] as const;

/** Such as "1.4 GB", counted as the Activity Monitor does: 1,024 MB are one GB. */
export function memorySize(bytes: number): string {
  const megabytes = bytes / 1024 ** 2;
  if (megabytes < 1000) return `${Math.round(megabytes)} MB`;
  const gigabytes = megabytes / 1024;
  return `${gigabytes < 10 ? gigabytes.toFixed(1) : Math.round(gigabytes)} GB`;
}

export const percent = (value: number): string => (value > 0 && value < 1 ? "<1%" : `${Math.round(value)}%`);
export const seconds = (milliseconds: number): string => `${(milliseconds / 1000).toFixed(1)} s`;

export const usePerformanceStore = defineStore("performance", () => {
  const now = shallowRef<PerformanceNow | null>(null);
  const history = shallowRef<PerformanceHistory | null>(null);
  const problem = shallowRef("");
  let wanted = 0;

  async function look(): Promise<void> {
    try {
      now.value = await performanceApi.now();
      problem.value = "";
    } catch (reason) {
      problem.value = `Could not measure: ${reason}`;
    }
  }

  async function load(hours: number): Promise<void> {
    const turn = ++wanted;
    try {
      const loaded = await performanceApi.history(hours);
      // Another range was chosen meanwhile.
      if (turn === wanted) history.value = loaded;
    } catch (reason) {
      if (turn === wanted) problem.value = `Could not read the history: ${reason}`;
    }
  }

  async function forget(hours: number): Promise<void> {
    try {
      await performanceApi.forget();
    } catch (reason) {
      problem.value = `Could not delete the history: ${reason}`;
      return;
    }
    await load(hours);
  }

  /** For an issue. It names no chat, no project and no person. */
  function report(range: string): string {
    if (!now.value || !history.value) return "";
    const { system, version, machineMemory, eachAgent } = now.value;
    const line = ({ memory, app, peak, cpu, freezes, longest, start, minutes }: VersionSum) =>
      [
        `${memorySize(memory)} on average`,
        `${memorySize(app)} of it the app`,
        `${memorySize(peak)} at most`,
        `${percent(cpu)} of the processor`,
        `${freezes} freezes${freezes > 0 ? ` (longest ${seconds(longest)})` : ""}`,
        ...(start === null ? [] : [`starts in ${seconds(start)}`]),
        `${minutes} min measured`,
      ].join(", ");
    return [
      `KrakenCode ${version} on ${system}, ${memorySize(machineMemory)} of memory`,
      `Now (${eachAgent.length} agents): ${PARTS.map(({ id, name }) => `${name} ${memorySize(now.value![id].memory)}, ${percent(now.value![id].cpu)}`).join("; ")}`,
      `${range}:`,
      ...history.value.versions.map((one) => `- ${one.version}: ${line(one)}`),
    ].join("\n");
  }

  return { now, history, problem, look, load, forget, report };
});
