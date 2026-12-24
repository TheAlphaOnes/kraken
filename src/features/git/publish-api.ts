import { invoke } from "@tauri-apps/api/core";

/** Mirrors `publish.rs` and `remote.rs` in `src-tauri/src/project`, and `writer.rs` of the agents. */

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
  /** The files that Git could not merge by itself. */
  conflicts: string[];
}

/** Takes the path of a project or of a worktree. */
export function publishOf(project: string) {
  return {
    /** Begins a repository in a folder that is in none. */
    init: () => invoke<void>("git_init", { project }),
    /** Commits these files and nothing else. Returns the name of the commit. */
    commit: (branch: string, paths: string[], message: string) =>
      invoke<string>("git_commit", { project, branch, paths, message }),
    /** Takes the last commit back. Its changes stay in the files. */
    undoCommit: (commit: string) => invoke<void>("git_undo_commit", { project, commit }),
    /** Makes files as in the last commit. Returns a snapshot from just before. */
    discard: (paths: string[]) => invoke<string>("git_discard", { project, paths }),
    /** Null when the folder is not in Git. */
    sync: () => invoke<Sync | null>("git_sync", { project }),
    /** Looks at the server. Fails instead of asking for a password. */
    fetch: () => invoke<void>("git_fetch", { project }),
    push: (branch: string) => invoke<void>("git_push", { project, branch }),
    /** Only goes forward. Fails when both have new commits. */
    pull: (branch: string) => invoke<void>("git_pull", { project, branch }),
    /** An agent writes the message for these files, with a small model. */
    writeCommit: (agent: string, paths: string[], credits: boolean) =>
      invoke<string>("agent_write_commit", { project, agent, paths, credits }),
  };
}
