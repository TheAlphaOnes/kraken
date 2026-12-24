import { defineStore } from "pinia";
import { shallowReactive } from "vue";
import { githubOf, type Item, type ItemKind, type Which } from "../git/github-api";
import { useProjectStore } from "../project/project-store";

/** One on GitHub, and the project that it belongs to. */
export interface ProjectItem extends Item {
  project: string;
}

export interface ItemList {
  items: ProjectItem[];
  /** One text can be true for several projects, such as a login that is missing. */
  problems: string[];
  isLooking: boolean;
}

/** The pull requests and issues of all projects. Kept, so that a list shows at once the next time. */
export const useItemsStore = defineStore("githubItems", () => {
  const projects = useProjectStore();
  const lists = shallowReactive(new Map<string, ItemList>());
  /** Comments that are not sent yet, by the address of what they are about. */
  const unsent = new Map<string, string>();

  function listOf(kind: ItemKind, which: Which): ItemList {
    return lists.get(`${kind} ${which}`) ?? { items: [], problems: [], isLooking: true };
  }

  async function look(kind: ItemKind, which: Which): Promise<void> {
    const key = `${kind} ${which}`;
    const before = lists.get(key);
    if (before?.isLooking) return;
    const change = (part: Partial<ItemList>) => lists.set(key, { ...listOf(kind, which), ...part });
    change({ isLooking: true });
    const places = projects.projects.filter(({ isMissing }) => !isMissing).map(({ path }) => path);
    const known = new Map(places.map((path) => [path, before?.items.filter(({ project }) => project === path) ?? []]));
    const failed = new Set<string>();
    await Promise.all(
      places.map(async (project) => {
        try {
          const found = await githubOf(project).items(kind, which);
          known.set(
            project,
            found.map((item) => ({ ...item, project })),
          );
        } catch (reason) {
          failed.add(String(reason));
        }
        change({ items: inOrder(known) });
      }),
    );
    change({ problems: [...failed], isLooking: false });
  }

  /** The open project first. Two folders can be of the same repository, which shows once. */
  function inOrder(known: Map<string, ProjectItem[]>): ProjectItem[] {
    const seen = new Set<string>();
    return [...known]
      .sort(([a], [b]) => Number(b === projects.openPath) - Number(a === projects.openPath))
      .flatMap(([, items]) => items)
      .filter(({ url }) => !seen.has(url) && seen.add(url));
  }

  return { listOf, look, unsent };
});
