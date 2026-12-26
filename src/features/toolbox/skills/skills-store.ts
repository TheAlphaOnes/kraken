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

/** Skills that belong together, such as those for a website. They go into a project in one go. */
export interface Profile {
  id: string;
  name: string;
  skills: Favorite[];
}

const FAVORITES_KEY = "kraken.favorite-skills";
const PROFILES_KEY = "kraken.skill-profiles";

/** Damaged ones are left out. */
function loadList<T>(key: string, isOne: (one: Partial<T> | null) => boolean): T[] {
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(key) ?? "[]");
    return Array.isArray(saved) ? saved.filter(isOne) : [];
  } catch {
    return [];
  }
}

const isFavorite = (one: Partial<Favorite> | null) =>
  [one?.source, one?.skillId, one?.name].every((text) => typeof text === "string");
const isProfile = (one: Partial<Profile> | null) =>
  typeof one?.id === "string" &&
  typeof one.name === "string" &&
  Array.isArray(one.skills) &&
  one.skills.every(isFavorite);

/** The site keeps signs in some ids, such as `ckm:design`, and drops them in others. */
const plainId = (id: string) => id.replace(/[^a-z0-9-]/g, "");

export const isSame = (a: { source: string | null; skillId: string }, b: SkillId) =>
  a.source === b.source && plainId(a.skillId) === plainId(b.skillId);

/** Other repositories can have a skill with the same id. */
export const keyOf = ({ source, skillId }: { source: string | null; skillId: string }) => `${source ?? ""}/${skillId}`;

export const textOf = (reason: unknown) => (reason instanceof Error ? reason.message : String(reason));

/** An add that would replace something, until the user answers. */
interface Replacing {
  skill: SkillId & { name: string };
  details: SkillDetails;
  taken: Extract<Added, { type: "taken" }>;
}

/** A skill in the version that would be added. */
interface Looked {
  skill: SkillId & { name: string };
  details: SkillDetails;
  /** The checks on skills.sh that it did not pass. */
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
  const favorites = ref(loadList<Favorite>(FAVORITES_KEY, isFavorite));
  const profiles = ref(loadList<Profile>(PROFILES_KEY, isProfile));
  /** The key of the skill that is being changed. */
  const busy = shallowRef<string | null>(null);
  const replacing = shallowRef<Replacing | null>(null);
  /** An add of skills that did not pass a check, until the user answers. */
  const doubted = shallowRef<Looked[] | null>(null);
  /** How many skills of a profile are done. */
  const progress = shallowRef<{ done: number; total: number } | null>(null);
  /** A skill that the user writes. Kept, so that a look at another view does not lose it. */
  const draft = reactive({ name: "", description: "", text: "" });

  watch(favorites, (favorites) => localStorage.setItem(FAVORITES_KEY, JSON.stringify(favorites)), { deep: true });
  watch(profiles, (profiles) => localStorage.setItem(PROFILES_KEY, JSON.stringify(profiles)), { deep: true });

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
    let failure = "";
    try {
      await action(project);
    } catch (reason) {
      failure = textOf(reason);
    }
    // Agents tell their skills only once.
    agents.forgetOffers();
    // Some of several can be there although another one failed.
    await load();
    if (failure) problem.value = failure;
    busy.value = null;
  }

  /** Adds what the user saw, or a newer version of what is there. */
  function add(skill: SkillId & { name: string }, details: SkillDetails, mayReplace = false): Promise<void> {
    return change(keyOf(skill), async (project) => {
      const taken = await put(project, skill, details, mayReplace);
      if (taken) replacing.value = { skill, details, taken };
    });
  }

  /** Returns what is in its place. Nothing is changed then. */
  async function put(project: string, skill: SkillId, details: SkillDetails, mayReplace = false) {
    if (!details.commit) return null;
    const added = await skillsApi.add(project, skill, details.commit, mayReplace);
    if (added.type === "taken") return added;
    updates.value = updates.value.filter((id) => id !== skill.skillId);
    for (const one of kept(skill)) one.hash = details.hash;
    return null;
  }

  /** The skill in the favorites and the profiles. */
  const kept = (skill: SkillId) =>
    [...favorites.value, ...profiles.value.flatMap(({ skills }) => skills)].filter((one) => isSame(one, skill));

  /** The skill as it is now. A failed check counts only for content that the user did not accept before. */
  async function look(skill: SkillId & { name: string }): Promise<Looked> {
    // Without an answer of the site a skill can still be added. Its page tells why there is none.
    const [details, audits] = await Promise.all([skillsApi.look(skill), skillsApi.audits(skill).catch(() => [])]);
    const isAccepted = kept(skill).some(({ hash }) => hash === details.hash);
    return { skill, details, failed: isAccepted ? [] : audits.filter(({ status }) => status === "fail") };
  }

  /** With one click. Asks first only when a check failed, or when something would be lost. */
  function addNow(skill: SkillId & { name: string }): Promise<void> {
    return change(keyOf(skill), async (project) => {
      const looked = await look(skill);
      if (looked.failed.length > 0) return void (doubted.value = [looked]);
      const taken = await put(project, skill, looked.details);
      if (taken) replacing.value = { skill, details: looked.details, taken };
    });
  }

  const missing = (profile: Profile) => profile.skills.filter((skill) => !installed(skill));

  /** Adds what the project does not have yet. One that fails does not hold up the others. */
  function addProfile(profile: Profile): Promise<void> {
    const wanted = missing(profile).map((skill) => ({ ...skill }));
    return change(profile.id, async (project) => {
      const doubts: Looked[] = [];
      const failures: string[] = [];
      for (const [done, skill] of wanted.entries()) {
        progress.value = { done, total: wanted.length };
        try {
          const looked = await look(skill);
          if (looked.failed.length > 0) doubts.push(looked);
          else if (await put(project, skill, looked.details)) failures.push(takenText(skill));
        } catch (reason) {
          failures.push(`${skill.name}: ${textOf(reason)}`);
        }
      }
      progress.value = null;
      if (doubts.length > 0) doubted.value = doubts;
      if (failures.length > 0) throw new Error(failures.join(" "));
    });
  }

  const takenText = ({ name }: { name: string }) =>
    `${name} was not added, because this project has another skill in its place.`;

  /** The user wants them although a check failed. */
  function acceptDoubted(): Promise<void> {
    const all = doubted.value ?? [];
    doubted.value = null;
    return change(all[0] ? keyOf(all[0].skill) : "", async (project) => {
      const failures: string[] = [];
      for (const { skill, details } of all) {
        try {
          if (await put(project, skill, details)) failures.push(takenText(skill));
        } catch (reason) {
          failures.push(`${skill.name}: ${textOf(reason)}`);
        }
      }
      if (failures.length > 0) throw new Error(failures.join(" "));
    });
  }

  function makeProfile(): Profile {
    profiles.value.push({ id: crypto.randomUUID(), name: "", skills: [] });
    return profiles.value[profiles.value.length - 1];
  }

  function removeProfile(id: string): void {
    profiles.value = profiles.value.filter((profile) => profile.id !== id);
  }

  function toggleInProfile(profile: Profile, { source, skillId, name }: SkillId & { name: string }): void {
    const at = profile.skills.findIndex((one) => isSame(one, { source, skillId }));
    if (at >= 0) profile.skills.splice(at, 1);
    else profile.skills.push({ source, skillId, name });
  }

  function remove(skill: ProjectSkill): Promise<void> {
    return change(keyOf(skill), (project) => skillsApi.remove(project, skill.places[0]));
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
    profiles,
    problem,
    offline,
    busy,
    replacing,
    doubted,
    progress,
    draft,
    cost,
    refresh,
    installed,
    hasUpdate,
    favorite,
    toggleFavorite,
    add,
    addNow,
    missing,
    addProfile,
    acceptDoubted,
    makeProfile,
    removeProfile,
    toggleInProfile,
    remove,
    make,
  };
});
