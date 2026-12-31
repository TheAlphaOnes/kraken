import { defineStore } from "pinia";
import { shallowReactive, shallowRef } from "vue";
import { useProjectStore } from "../../project/project-store";
import type { LimitWindow } from "../conversation";
import type { Agent } from "./agent";
import { agentApi, type Limits } from "./api";

/** An agent starts for each question, so it is not asked more often. */
const FRESH = 5 * 60_000;
/** From here on the user should know, in percent. */
export const NEARLY_USED = 90;

interface Known {
  /** Null when the agent does not tell. Missing until it answered. */
  limits?: Limits | null;
  error?: string;
  isLoading: boolean;
  askedAt: number;
}

/** How much of the user's plan is used, for each agent. */
export const useLimitsStore = defineStore("limits", () => {
  const projects = useProjectStore();
  const known = shallowReactive<Record<string, Known>>({});

  // A limit starts again while the app is open.
  const now = shallowRef(Date.now());
  window.setInterval(() => (now.value = Date.now()), 30_000);

  /** `isUrgent` asks again, also when the last answer is fresh. */
  async function load({ id }: Agent, isUrgent = false): Promise<void> {
    const project = projects.openPath;
    const before = known[id];
    if (!project || before?.isLoading || (!isUrgent && before && Date.now() - before.askedAt < FRESH)) return;
    known[id] = { limits: before?.limits, isLoading: true, askedAt: Date.now() };
    try {
      const limits = await agentApi.limits(project, id);
      // A limit that only the error of a reply told, such as that of free models, is not in the answer.
      const told = (known[id].limits?.windows ?? []).filter(
        ({ id, isReached, resetsAt }) =>
          isReached && resetsAt && resetsAt > Date.now() && !limits?.windows.some((window) => window.id === id),
      );
      known[id] = {
        limits: limits && { ...limits, windows: [...limits.windows, ...told] },
        isLoading: false,
        askedAt: Date.now(),
      };
    } catch (reason) {
      known[id] = { limits: known[id].limits, error: String(reason), isLoading: false, askedAt: Date.now() };
    }
  }

  /** While it answers, an agent tells about the limits that changed. */
  function change(id: string, changed: LimitWindow[]): void {
    const { limits, isLoading = false, askedAt = 0 } = known[id] ?? {};
    const rest = (limits?.windows ?? []).filter((window) => !changed.some((next) => next.id === window.id));
    const windows = [...rest, ...changed].sort((a, b) => a.id.localeCompare(b.id));
    known[id] = { limits: { plan: limits?.plan ?? null, windows }, isLoading, askedAt };
  }

  /** After its reset a limit is unused, until the agent says more. */
  function windowsOf({ id }: Agent): LimitWindow[] {
    return (known[id]?.limits?.windows ?? []).map((window) =>
      window.resetsAt !== null && window.resetsAt <= now.value
        ? { ...window, used: 0, resetsAt: null, isReached: false }
        : window,
    );
  }

  /** It answered, and has no limits to tell, such as OpenCode for the providers that it only passes on. */
  function isSilent(agent: Agent): boolean {
    const { limits, error } = known[agent.id] ?? {};
    return limits !== undefined && !error && windowsOf(agent).length === 0;
  }

  /** The limit that the user is about to reach. */
  function tightest(agent: Agent): LimitWindow | null {
    const near = windowsOf(agent).filter(({ used, isReached }) => isReached || used >= NEARLY_USED);
    return near.sort((a, b) => Number(b.isReached) - Number(a.isReached) || b.used - a.used)[0] ?? null;
  }

  /**
   * When an agent may answer again. Null when no limit is reached, or the agent does not tell. The first of several,
   * because one can be of another model. If it was not enough, the next failure tells the next time.
   */
  function resetOf(agent: Agent): number | null {
    const resets = windowsOf(agent).flatMap(({ isReached, resetsAt }) => (isReached && resetsAt ? [resetsAt] : []));
    return resets.length > 0 ? Math.min(...resets) : null;
  }

  return { known, load, change, windowsOf, isSilent, tightest, resetOf };
});

/** The same in one or two words, such as "8:40 PM" or "Mon 4". */
export function shortReset({ resetsAt }: LimitWindow): string {
  if (resetsAt === null) return "";
  const date = new Date(resetsAt);
  return resetsAt - Date.now() < 24 * 3_600_000
    ? date.toLocaleTimeString([], { hour: "numeric", minute: "2-digit" })
    : date.toLocaleDateString([], { weekday: "short", day: "numeric" });
}

/** Such as "It starts again at 8:40 PM." Empty when it is not known. */
export function resetText({ resetsAt }: LimitWindow): string {
  if (resetsAt === null) return "";
  const date = new Date(resetsAt);
  const time = date.toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });
  if (date.toDateString() === new Date().toDateString()) return `It starts again at ${time}.`;
  const day = date.toLocaleDateString([], { weekday: "short", month: "short", day: "numeric" });
  return `It starts again on ${day}, at ${time}.`;
}
