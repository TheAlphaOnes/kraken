import { defineStore } from "pinia";
import type { GithubLink } from "../../ui/markdown/github-links";
import { githubOf, type ItemDetails } from "../git/github-api";
import { useProjectStore } from "../project/project-store";

/** So long, what GitHub said about one counts as new. */
const FRESH = 60_000;

/** What the app knows about a link to a pull request or an issue. Asked only when the user wants to see it. */
export const useLinksStore = defineStore("githubLinks", () => {
  const projects = useProjectStore();
  const names = new Map<string, Promise<string[]>>();
  const known = new Map<string, { at: number; details: Promise<ItemDetails> }>();

  function namesOf(project: string): Promise<string[]> {
    const before = names.get(project);
    if (before) return before;
    const asked = githubOf(project)
      .names()
      .catch((reason: unknown): string[] => {
        console.warn("Could not tell the repository of a project.", reason);
        return [];
      })
      .then((found) => {
        // It can come to GitHub later.
        if (found.length === 0) names.delete(project);
        return found;
      });
    names.set(project, asked);
    return asked;
  }

  /** The project that a link belongs to, the open one first. */
  async function projectOf({ repository }: GithubLink): Promise<string | null> {
    const wanted = repository.toLowerCase();
    const paths = projects.projects.filter(({ isMissing }) => !isMissing).map(({ path }) => path);
    paths.sort((a, b) => Number(b === projects.openPath) - Number(a === projects.openPath));
    const all = await Promise.all(paths.map(async (path) => ({ path, names: await namesOf(path) })));
    return all.find(({ names }) => names.some((name) => name.toLowerCase() === wanted))?.path ?? null;
  }

  /** Null for what the app cannot read: another kind, or a repository that is no project here. */
  async function read(link: GithubLink): Promise<{ project: string; details: ItemDetails } | null> {
    if ((link.kind !== "pullRequest" && link.kind !== "issue") || link.number === null) return null;
    const project = await projectOf(link);
    if (!project) return null;
    const key = `${link.repository}#${link.number}`.toLowerCase();
    const before = known.get(key);
    const isFresh = before && Date.now() - before.at < FRESH;
    const details = isFresh ? before.details : githubOf(project).read(link.kind, link.number);
    if (!isFresh) known.set(key, { at: Date.now(), details });
    try {
      const found = await details;
      // A fork has other ones under the same numbers.
      return found.url.toLowerCase().includes(`/${link.repository.toLowerCase()}/`)
        ? { project, details: found }
        : null;
    } catch (reason) {
      known.delete(key);
      throw reason;
    }
  }

  return { read };
});
