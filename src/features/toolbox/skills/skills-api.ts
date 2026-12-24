import { invoke } from "@tauri-apps/api/core";

/** Mirrors `src-tauri/src/skills`. A skill is named by its repository on GitHub and its id there. */

export interface SkillId {
  /** Such as `owner/name`. */
  source: string;
  skillId: string;
}

/** One that skills.sh lists. */
export interface ListedSkill extends SkillId {
  name: string;
  installs: number;
}

export interface ProjectSkill {
  name: string;
  description: string;
  /** Its folders, from the folder of the project. One that was added has two. */
  places: string[];
  /** Null for one that is not from GitHub. */
  source: string | null;
  skillId: string;
  /** Its files are not as they were added. */
  isEdited: boolean;
  /** Its name and description are in front of an agent in every chat. */
  isAlwaysRead: boolean;
}

export interface SkillDetails {
  name: string;
  description: string;
  /** The instructions, in Markdown. */
  text: string;
  files: { path: string; size: number; isScript: boolean }[];
  /** Changes when a file does. */
  hash: string;
  license: string | null;
  /** Null for one that was read in the project. */
  commit: string | null;
  /** In the repository. */
  folder: string | null;
}

/** What one of those who check skills says. */
export interface Audit {
  provider: string;
  /** Such as `pass`, `warn` or `fail`. */
  status: string;
  summary: string;
  auditedAt: string;
}

/** Taken when something is there that would be lost. Nothing is changed then. */
export type Added = { type: "added" } | { type: "taken"; isEdited: boolean; source: string | null };

export const skillsApi = {
  popular: () => invoke<ListedSkill[]>("skills_popular"),
  search: (query: string) => invoke<ListedSkill[]>("skills_search", { query }),
  audits: ({ source, skillId }: SkillId) => invoke<Audit[]>("skills_audits", { source, skill: skillId }),
  /** As it is now in its repository. */
  look: ({ source, skillId }: SkillId) => invoke<SkillDetails>("skill_look", { source, skill: skillId }),
  inProject: (project: string) => invoke<ProjectSkill[]>("skills_in_project", { project }),
  /** The ids of those with a newer version. */
  withUpdate: (project: string) => invoke<string[]>("skills_with_update", { project }),
  /** One of the project, by one of its folders. */
  open: (project: string, path: string) => invoke<SkillDetails>("skill_open", { project, path }),
  add: (project: string, { source, skillId }: SkillId, commit: string, mayReplace: boolean) =>
    invoke<Added>("skill_add", { project, source, skill: skillId, commit, mayReplace }),
  remove: (project: string, path: string) => invoke<void>("skill_remove", { project, path }),
  /** Returns the folder of the new skill. */
  make: (project: string, name: string, description: string, text: string) =>
    invoke<string>("skill_make", { project, name, description, text }),
};
