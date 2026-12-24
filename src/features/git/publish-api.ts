import { invoke } from "@tauri-apps/api/core";

/** Mirrors `src-tauri/src/project/publish.rs`, and `writer.rs` of the agents. */

/** Takes the path of a project or of a worktree. */
export function publishOf(project: string) {
  return {
    /** Commits these files and nothing else. Returns the name of the commit. */
    commit: (branch: string, paths: string[], message: string) =>
      invoke<string>("git_commit", { project, branch, paths, message }),
    /** Takes the last commit back. Its changes stay in the files. */
    undoCommit: (commit: string) => invoke<void>("git_undo_commit", { project, commit }),
    /** Makes files as in the last commit. Returns a snapshot from just before. */
    discard: (paths: string[]) => invoke<string>("git_discard", { project, paths }),
    /** An agent writes the message for these files, with a small model. */
    writeCommit: (agent: string, paths: string[], credits: boolean) =>
      invoke<string>("agent_write_commit", { project, agent, paths, credits }),
  };
}
