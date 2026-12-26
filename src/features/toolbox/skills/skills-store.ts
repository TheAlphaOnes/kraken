import { defineStore, storeToRefs } from "pinia";
import { computed, reactive, ref, shallowRef, watch } from "vue";
import { useAgentsStore } from "../../chat/agents/agents-store";
import { useProjectStore } from "../../project/project-store";
import {
  skillsApi,
  type Added,
  type Audit,
  type ListedSkill,
  type ProjectSkill,
  type SkillDetails,
  type SkillId,
} from "./skills-api";

/** A skill that the user wants at hand in every project. */
export interface Favorite extends SkillId {
  name: string;
  /** The content that the user saw or added. A failed check of it is not asked about again. */
  hash?: string;
}

const FAVORITES_KEY = "kraken.favorite-skills";

function loadFavorites(): Favorite[] {
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(FAVORITES_KEY) ?? "[]");
    const isFavorite = (one: Partial<Favorite> | null) =>
      [one?.source, one?.skillId, one?.name].every((text) => typeof text === "string");
    return Array.isArray(saved) ? saved.filter(isFavorite) : [];
  } catch {
    return []; // Damaged favorites fall back to none.
  }
}

/** The site keeps signs in some ids, such as `ckm:design`, and drops them in others. */
const plainId = (id: string) => id.replace(/[^a-z0-9-]/g, "");

export const isSame = (a: { source: string | null; skillId: string }, b: SkillId) =>
  a.source === b.source && plainId(a.skillId) === plainId(b.skillId);

export const textOf = (reason: unknown) => (reason instanceof Error ? reason.message : String(reason));

/** An add that would replace something, until the user answers. */
interface Replacing {
  skill: SkillId & { name: string };
  details: SkillDetails;
  taken: Extract<Added, { type: "taken" }>;
}

/** An add of a skill that did not pass a check, until the user answers. */
interface Doubted {
  skill: SkillId & { name: string };
  details: SkillDetails;
  failed: Audit[];
}

/** The skills of the open project, the favorites of the user, and what is popular. */
export const useSkillsStore = defineStore("skills", () => {
  const projects = useProjectStore();
  const agents = useAgentsStore();
  const { openPath, revision } = storeToRefs(projects);

  const inProject = shallowRef<ProjectSkill[]>([]);
  const updates = shallowRef<string[]>([]);
  const problem = shallowRef("");
  /** Why the network did not answer. What is on the computer still shows. */
  const offline = shallowRef("");
  const popular = shallowRef<ListedSkill[] | null>(null);
  const favorites = ref(loadFavorites());
  /** The key of the skill that is being changed. */
  const busy = shallowRef<string | null>(null);
  const replacing = shallowRef<Replacing | null>(null);
  const doubted = shallowRef<Doubted | null>(null);
  /** A skill that the user writes. Kept, so that a look at another view does not lose it. */
  const draft = reactive({ name: "", description: "", text: "" });

  watch(favorites, (favorites) => localStorage.setItem(FAVORITES_KEY, JSON.stringify(favorites)), { deep: true });

  async function load(): Promise<void> {
    const project = openPath.value;
    try {
      const found = project ? await skillsApi.inProject(project) : [];
      if (project !== openPath.value) return;
      inProject.value = found;
      problem.value = "";
    } catch (reason) {
      if (project === openPath.value) problem.value = textOf(reason);
    }
  }

  async function lookForUpdates(): Promise<void> {
    const project = openPath.value;
    if (!project) return;
    try {
      const found = await skillsApi.withUpdate(project);
      if (project === openPath.value) updates.value = found;
    } catch (reason) {
      offline.value = textOf(reason);
    }
  }

  async function loadPopular(): Promise<void> {
    if (popular.value) return;
    try {
      popular.value = await skillsApi.popular();
    } catch (reason) {
      offline.value = textOf(reason);
    }
  }

  /** When the tab opens. */
  function refresh(): void {
    offline.value = "";
    void load();
    void lookForUpdates();
    void loadPopular();
  }

  watch(openPath, () => {
    inProject.value = [];
    updates.value = [];
    void load();
    void lookForUpdates();
  });
  watch(revision, load);

  const installed = (skill: SkillId) => inProject.value.find((one) => isSame(one, skill));
  const hasUpdate = (skill: ProjectSkill) => !!skill.source && updates.value.includes(skill.skillId);
  const favorite = (skill: SkillId) => favorites.value.find((one) => isSame(one, skill));

  /** The hash is only of content that the user saw. */
  function toggleFavorite({ source, skillId, name }: Favorite, hash?: string): void {
    favorites.value = favorite({ source, skillId })
      ? favorites.value.filter((one) => !isSame(one, { source, skillId }))
      : [...favorites.value, { source, skillId, name, hash }];
  }

  /** What agents read in every chat, in tokens. Nobody can count it exactly, because each model does it in its own way. */
  const cost = computed(() => {
    const read = inProject.value.filter(({ isAlwaysRead }) => isAlwaysRead);
    const letters = read.reduce((sum, { name, description }) => sum + name.length + description.length, 0);
    return { skills: read.length, tokens: Math.ceil(letters / 4) };
  });

  /** One change at a time. */
  async function change(key: string, action: (project: string) => Promise<void>): Promise<void> {
    const project = openPath.value;
    if (!project || busy.value) return;
    busy.value = key;
    problem.value = "";
    try {
      await action(project);
      // Agents tell their skills only once.
      agents.forgetOffers();
      await load();
    } catch (reason) {
      problem.value = textOf(reason);
    } finally {
      busy.value = null;
    }
  }

  /** Adds what the user saw, or a newer version of what is there. */
  function add(skill: SkillId & { name: string }, details: SkillDetails, mayReplace = false): Promise<void> {
    return change(skill.skillId, (project) => put(project, skill, details, mayReplace));
  }

  async function put(project: string, skill: SkillId & { name: string }, details: SkillDetails, mayReplace: boolean) {
    if (!details.commit) return;
    const added = await skillsApi.add(project, skill, details.commit, mayReplace);
    if (added.type === "taken") {
      replacing.value = { skill, details, taken: added };
      return;
    }
    updates.value = updates.value.filter((id) => id !== skill.skillId);
    const starred = favorite(skill);
    if (starred) starred.hash = details.hash;
  }

  /** With one click. Asks first only when a check failed for content that the user did not accept before. */
  function addNow(skill: SkillId & { name: string }): Promise<void> {
    return change(skill.skillId, async (project) => {
      const [details, failed] = await Promise.all([skillsApi.look(skill), failedAudits(skill)]);
      if (failed.length > 0 && details.hash !== favorite(skill)?.hash) doubted.value = { skill, details, failed };
      else await put(project, skill, details, false);
    });
  }

  /** None when the site does not answer, because a skill can be added without it. Its page tells why. */
  async function failedAudits(skill: SkillId): Promise<Audit[]> {
    const audits = await skillsApi.audits(skill).catch(() => []);
    return audits.filter(({ status }) => status === "fail");
  }

  function remove(skill: ProjectSkill): Promise<void> {
    return change(skill.skillId, (project) => skillsApi.remove(project, skill.places[0]));
  }

  /** Makes a skill of the draft. Null when that did not work. */
  async function make(): Promise<ProjectSkill | null> {
    let place = "";
    await change("draft", async (project) => {
      place = await skillsApi.make(project, draft.name, draft.description, draft.text);
      Object.assign(draft, { name: "", description: "", text: "" });
    });
    return inProject.value.find(({ places }) => places.includes(place)) ?? null;
  }

  return {
    inProject,
    popular,
    favorites,
    problem,
    offline,
    busy,
    replacing,
    doubted,
    draft,
    cost,
    refresh,
    installed,
    hasUpdate,
    favorite,
    toggleFavorite,
    add,
    addNow,
    remove,
    make,
  };
});
