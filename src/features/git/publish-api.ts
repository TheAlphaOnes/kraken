import { invoke } from "@tauri-apps/api/core";
import type { Commit } from "../project/git-api";

/** Mirrors `publish.rs`, `unfinished.rs` `join.rs` and `remote.rs` in `src-tauri/src/project`, and `writer.rs` of the agents. */

/** How the open branch and the one on the server differ. */
export interface Sync {
  /** The name of the server, such as `origin`. Null when the repository has none. */
  remote: string | null;
  /** The branch is there. */
  isPublished: boolean;
  /** Commits that only one of them has. */
  ahead: number;
  behind: number;
  /** The main branch. Null when nobody told. */
  defaultBranch: string | null;
  /** What the user began, often stopped by conflicts. */
  unfinished: "merge" | "cherryPick" | "revert" | "rebase" | null;
  conflicts: Conflict[];
}

/** A file that Git could not merge by itself. */
export interface Conflict {
  path: string;
  /** The marks of Git are still in it. One that is not text, or that one side removed, never has them. */
  hasMarks: boolean;
}

/** Some hunks of a file. */
export interface Part {
  path: string;
  /** As it was when the user chose. A file with another one by now is refused. */
  patch: string;
  /** Their places in the patch, from 0. */
  hunks: number[];
}

export type Way = "merge" | "rebase";

/** In words, for the user. */
export const UNFINISHED = { merge: "merge", cherryPick: "cherry-pick", revert: "revert", rebase: "rebase" } as const;

/** Takes the path of a project or of a worktree. */
export function publishOf(project: string) {
  return {
    /** Begins a repository in a folder that is in none. */
    init: () => invoke<void>("git_init", { project }),
    /** Commits these files, or only parts of them, and nothing else. Returns the name of the commit. */
    commit: (branch: string, paths: string[], parts: Part[], message: string) =>
      invoke<string>("git_commit", { project, branch, paths, parts, message }),
    /** Takes the last commit back. Its changes stay in the files. */
    undoCommit: (commit: string) => invoke<void>("git_undo_commit", { project, commit }),
    /** Makes files as in the last commit. Returns a snapshot from just before. */
    discard: (paths: string[]) => invoke<string>("git_discard", { project, paths }),
    /** The same for some hunks of one file. */
    discardPart: (part: Part) => invoke<string>("git_discard_part", { project, part }),
    /** Goes on with a merge or a rebase that stopped. False when it stopped again. */
    finish: () => invoke<boolean>("git_finish", { project }),
    /** Goes back to before it. */
    cancel: () => invoke<void>("git_cancel", { project }),
    /** Null when the folder is not in Git. */
    sync: () => invoke<Sync | null>("git_sync", { project }),
    /** The commits that the server does not have, the newest first. */
    unpushed: () => invoke<Commit[]>("git_unpushed", { project }),
    /** Looks at the server. Fails instead of asking for a password. */
    fetch: () => invoke<void>("git_fetch", { project }),
    /** Ends the commit, push, pull or publishing that goes on. */
    stop: () => invoke<void>("git_stop", { key: project }),
    push: (branch: string) => invoke<void>("git_push", { project, branch }),
    /** Only goes forward. Fails when both have new commits. */
    pull: (branch: string) => invoke<void>("git_pull", { project, branch }),
    /** Why a rebase would do harm. Null when it can be done. */
    rebaseProblem: (branch: string) => invoke<string | null>("git_rebase_problem", { project, branch }),
    /** Brings the commits of both sides together. False when it stopped at a conflict. */
    join: (branch: string, way: Way) => invoke<boolean>("git_join", { project, branch, way }),
    /** An agent writes the message for these files, with a small model. */
    writeCommit: (agent: string, paths: string[], parts: Part[], credits: boolean) =>
      invoke<string>("agent_write_commit", { project, agent, paths, parts, credits }),
  };
}
