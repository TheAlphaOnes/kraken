import { defineStore } from "pinia";
import { shallowReactive } from "vue";
import { githubOf, type Run, type RunState } from "../git/github-api";
import { useProjectStore } from "../project/project-store";
import { problemText } from "./begin-chat";

/** A run on GitHub Actions, and the project that it belongs to. */
export interface ProjectRun extends Run {
  project: string;
}

interface RunsOf {
  runs: ProjectRun[];
  problem: string;
  isLooking: boolean;
}

export const RUN_STATES: Record<RunState, string> = {
  queued: "Queued",
  waiting: "Waits for approval",
  running: "Running",
  passed: "Passed",
  failed: "Failed",
  cancelled: "Cancelled",
  skipped: "Skipped",
};

/** It changes by itself. One that waits for somebody can take days. */
export const isActive = ({ state }: { state: RunState }) => state === "running" || state === "queued";

export type WhichRuns = "all" | "active" | "failed";
export const WHICH_RUNS = [
  { value: "all", label: "All" },
  { value: "active", label: "Running" },
  { value: "failed", label: "Failed" },
] as const satisfies { value: WhichRuns; label: string }[];

export const isOf = (which: WhichRuns, run: Run) =>
  which === "all" || (which === "failed" ? run.state === "failed" : isActive(run) || run.state === "waiting");

export const noRunsText = (which: WhichRuns) =>
  ({ all: "No workflow has run yet.", active: "Nothing is running.", failed: "None of the last runs failed." })[which];

/** The last runs of each project. Kept, so that they show at once the next time. */
export const useRunsStore = defineStore("githubRuns", () => {
  const projects = useProjectStore();
  const known = shallowReactive(new Map<string, RunsOf>());

  const runsOf = (project: string): RunsOf => known.get(project) ?? { runs: [], problem: "", isLooking: true };

  async function look(project: string): Promise<void> {
    if (known.get(project)?.isLooking) return;
    known.set(project, { ...runsOf(project), isLooking: true });
    try {
      const runs = (await githubOf(project).runs()).map((run) => ({ ...run, project }));
      known.set(project, { runs, problem: "", isLooking: false });
    } catch (reason) {
      known.set(project, { ...runsOf(project), problem: problemText(reason), isLooking: false });
    }
  }

  /** What the page of a run knows by now. */
  function update(run: ProjectRun): void {
    const before = known.get(run.project);
    if (before) known.set(run.project, { ...before, runs: before.runs.map((one) => (one.id === run.id ? run : one)) });
  }

  /** The open one first. */
  const places = () =>
    projects.projects
      .filter(({ isMissing }) => !isMissing)
      .map(({ path }) => path)
      .sort((a, b) => Number(b === projects.openPath) - Number(a === projects.openPath));

  /** Two folders can be of the same repository, which shows once. */
  function all(): ProjectRun[] {
    const seen = new Set<string>();
    return places()
      .flatMap((project) => runsOf(project).runs)
      .filter(({ url }) => !seen.has(url) && seen.add(url));
  }

  return { runsOf, look, update, places, all };
});
