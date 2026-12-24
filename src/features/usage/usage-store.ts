import { defineStore } from "pinia";
import { computed, shallowRef } from "vue";
import type { Agent } from "../chat/agents/agent";
import { useAgentsStore } from "../chat/agents/agents-store";
import { agentApi, type Day, type Spent, type Tokens } from "../chat/agents/api";
import { useProjectStore } from "../project/project-store";

export interface AgentUsage extends Tokens {
  agent: Agent;
  /** Its tokens on each day. */
  days: number[];
  /** The one that used the most first. */
  models: ({ name: string } & Tokens)[];
}

interface History {
  days: Day[];
  /** The agent that used the most first. */
  agents: AgentUsage[];
  /** The names of those that keep no counts. */
  silent: string[];
  errors: string[];
}

export const sum = ({ input, cached, output }: Tokens): number => input + cached + output;

function add(total: Tokens, more: Tokens): void {
  total.input += more.input;
  total.cached += more.cached;
  total.output += more.output;
}

const nothing = (): Tokens => ({ input: 0, cached: 0, output: 0 });

/** The last days, up to today. */
function lastDays(count: number): Day[] {
  const today = new Date();
  return Array.from({ length: count }, (_, i) => {
    const day = new Date(today.getFullYear(), today.getMonth(), today.getDate() - (count - 1 - i));
    const two = (part: number) => String(part).padStart(2, "0");
    return { date: `${day.getFullYear()}-${two(day.getMonth() + 1)}-${two(day.getDate())}`, start: day.getTime() };
  });
}

function usageOf(agent: Agent, spent: Spent[], dayCount: number): AgentUsage {
  const usage: AgentUsage = { agent, ...nothing(), days: new Array<number>(dayCount).fill(0), models: [] };
  const models = new Map<string, { name: string } & Tokens>();
  for (const entry of spent) {
    let model = models.get(entry.model);
    if (!model) models.set(entry.model, (model = { name: entry.model || "Unknown model", ...nothing() }));
    add(model, entry);
    add(usage, entry);
    usage.days[entry.day] += sum(entry);
  }
  usage.models = [...models.values()].sort((a, b) => sum(b) - sum(a));
  return usage;
}

/** The tokens of all agents, from the history that they keep on this computer. */
export const useUsageStore = defineStore("usage", () => {
  const agents = useAgentsStore();
  const projects = useProjectStore();

  const history = shallowRef<History | null>(null);
  const isLoading = shallowRef(false);
  let last = 0;

  /** The earlier numbers stay until all of the new ones are there. */
  async function load(dayCount: number): Promise<void> {
    const project = projects.openPath;
    if (!project) return;
    const turn = ++last;
    isLoading.value = true;
    const next: History = { days: lastDays(dayCount), agents: [], silent: [], errors: [] };
    await Promise.all(
      agents.all.map(async (agent) => {
        try {
          const spent = await agentApi.history(project, agent.id, next.days);
          if (!spent) next.silent.push(agent.name);
          else if (spent.length > 0) next.agents.push(usageOf(agent, spent, dayCount));
        } catch (reason) {
          next.errors.push(String(reason));
        }
      }),
    );
    if (turn !== last) return; // Another range was chosen meanwhile.
    next.agents.sort((a, b) => sum(b) - sum(a));
    history.value = next;
    isLoading.value = false;
  }

  const total = computed(() => {
    const all = nothing();
    history.value?.agents.forEach((usage) => add(all, usage));
    return all;
  });

  return { history, total, isLoading, load };
});
