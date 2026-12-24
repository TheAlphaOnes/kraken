import { invoke } from "@tauri-apps/api/core";

/** Mirrors `src-tauri/src/project/git.rs`. */

export interface Head {
  /** Null when a commit without a branch is open. */
  branch: string | null;
  /** The short name of the commit. Null before the first one. */
  commit: string | null;
}

export interface Branch {
  /** With the name of its remote when it is only there, such as `origin/main`. */
  name: string;
  isRemote: boolean;
  /** The folder that has it open. Git allows one for each branch. */
  folder: string | null;
}

type ChangeKind = "added" | "changed" | "removed";

/** A file that is not as in the last commit. */
export interface Change {
  path: string;
  kind: ChangeKind;
  /** Lines. Null for a file that is large or not text. */
  added: number | null;
  removed: number | null;
}

/** What the files are compared with. Null is the last commit. */
export type Scope =
  /** Everything that the branch adds, committed or not. */
  | { type: "base"; base: string }
  /** What one commit did. */
  | { type: "commit"; commit: string }
  | null;

export interface Commit {
  name: string;
  subject: string;
  author: string;
  /** In milliseconds. */
  time: number;
}

/** The snapshots around one reply. */
export interface Span {
  before: string;
  /** Missing when the app closed in the middle of the reply. */
  after?: string;
}

/** A file, and the snapshot to take it from. */
export interface Earlier {
  path: string;
  tree: string;
}

export interface Touched extends Earlier {
  /** What happened to the file since. */
  kind: ChangeKind;
}

/** Takes the path of a project or of a worktree. */
export function gitOf(project: string) {
  return {
    /** Null when the project is not in Git. */
    head: () => invoke<Head | null>("git_head", { project }),
    /** The last used first. */
    branches: () => invoke<Branch[]>("git_branches", { project }),
    /** Opens a branch, or makes it from what is open. */
    switch: (branch: string, isNew: boolean) => invoke<void>("git_switch", { project, branch, isNew }),
    /** Makes a folder for a chat, on a new branch that begins at `base`. */
    addWorktree: (title: string, base: string) =>
      invoke<{ path: string; branch: string }>("git_add_worktree", { project, title, base }),
    /** The branch stays. Fails when there are changes that are not committed. */
    removeWorktree: (worktree: string) => invoke<void>("git_remove_worktree", { project, worktree }),
    /** Null when the project is not in Git. */
    changes: (scope: Scope = null) => invoke<Change[] | null>("git_changes", { project, scope }),
    /** The last ones, the newest first. */
    commits: () => invoke<Commit[]>("git_commits", { project }),
    /** Empty for a file that is large or not text. */
    patch: (path: string, scope: Scope = null) => invoke<string>("git_patch", { project, path, scope }),
    /** Remembers every file. Null when the project is not in Git. */
    snapshot: () => invoke<string | null>("git_snapshot", { project }),
    /** The files that changed during the replies, and are not as before them. */
    touched: (spans: Span[]) => invoke<Touched[]>("git_touched", { project, spans }),
    /** Returns a snapshot from just before, to take it back. */
    putBack: (files: Earlier[]) =>
      invoke<string>("git_put_back", { project, files: files.map(({ path, tree }) => ({ path, tree })) }),
  };
}
