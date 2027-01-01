import { invoke } from "@tauri-apps/api/core";

/** Mirrors `git.rs` and `worktrees.rs` in `src-tauri/src/project`. */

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
  /** The name that it had before. */
  from?: string;
  kind: ChangeKind;
  /** Lines. Null for a file that is large or not text. */
  added: number | null;
  removed: number | null;
}

export interface LineSum {
  added: number;
  removed: number;
}

export function sumOf(changes: readonly Change[]): LineSum {
  const sum = (key: "added" | "removed") => changes.reduce((total, change) => total + (change[key] ?? 0), 0);
  return { added: sum("added"), removed: sum("removed") };
}

/** What the files are compared with. Null is the last commit. */
export type Scope =
  /** Everything that the branch adds, committed or not. */
  | { type: "base"; base: string }
  /** What one commit did. */
  | { type: "commit"; commit: string }
  | null;

/** What one reply did, by its snapshots. */
export interface ReplyScope {
  type: "reply";
  before: string;
  after: string;
}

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

/** One that was just made, or that already had the branch open. */
export interface Worktree {
  path: string;
  branch: string;
  /** What did not go as expected, for the user. */
  notes: string[];
  /** The user wants it to run in the new folder. Empty for none. */
  command: string;
}

/** What a new worktree gets, because Git only brings what is committed. */
export interface WorktreeSetup {
  /** Files that Git ignores, such as `.env`. */
  files: string[];
  command: string;
}

export interface KeptWorktree {
  path: string;
  /** Null when a commit without a branch is open. */
  branch: string | null;
  isMissing: boolean;
  /** How many files are not committed. */
  changes: number;
}

type Snapshot = Promise<string | null>;
const taking = new Map<string, Snapshot>();
const waiting = new Map<string, Snapshot>();

/**
 * Many agents can work in one folder, and each looks at the files after each of its tools. So one snapshot is taken
 * at a time, and all who ask meanwhile share the next one. Never the one that is being taken: it can have passed a
 * file that was written since.
 */
function snapshotOf(project: string): Snapshot {
  const next = waiting.get(project);
  if (next) return next;
  const now = taking.get(project);
  if (!now) return takeSnapshot(project);
  const begin = (): Snapshot => {
    waiting.delete(project);
    return takeSnapshot(project);
  };
  const shared = now.then(begin, begin);
  waiting.set(project, shared);
  return shared;
}

function takeSnapshot(project: string): Snapshot {
  const snapshot = invoke<string | null>("git_snapshot", { project }).finally(() => taking.delete(project));
  taking.set(project, snapshot);
  return snapshot;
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
    /** Fails when it has commits that no other branch has. */
    renameBranch: (from: string, to: string) => invoke<void>("git_rename_branch", { project, from, to }),
    deleteBranch: (branch: string) => invoke<void>("git_delete_branch", { project, branch }),
    /** Makes a folder for a chat, on a new branch that begins at `base`. `source` is where the chat was before. */
    addWorktree: (title: string, base: string, source: string) =>
      invoke<Worktree>("git_add_worktree", { project, title, base, source }),
    /** Null while the folder is there. The branch is null when it is gone too. */
    goneWorktree: (worktree: string) =>
      invoke<{ branch: string | null } | null>("git_gone_worktree", { project, worktree }),
    /** Makes the folder again, from its branch. */
    restoreWorktree: (worktree: string) => invoke<Worktree>("git_restore_worktree", { project, worktree }),
    /** The branch stays. Without `force`, it fails when there are changes that are not committed. */
    removeWorktree: (worktree: string, force = false) =>
      invoke<void>("git_remove_worktree", { project, worktree, force }),
    /** Those of the app, and its branches that are merged and open nowhere. */
    worktrees: () => invoke<{ worktrees: KeptWorktree[]; merged: string[] }>("git_worktrees", { project }),
    worktreeSetup: () => invoke<WorktreeSetup & { suggestions: string[] }>("git_worktree_setup", { project }),
    changeWorktreeSetup: (setup: WorktreeSetup) => invoke<void>("git_change_worktree_setup", { project, setup }),
    /** Null when the project is not in Git. */
    changes: (scope: Scope | ReplyScope = null) => invoke<Change[] | null>("git_changes", { project, scope }),
    /** The last ones, the newest first. */
    commits: () => invoke<Commit[]>("git_commits", { project }),
    /** Empty for a file that is large or not text. */
    patch: ({ path, from }: Pick<Change, "path" | "from">, scope: Scope | ReplyScope = null, ignoresSpace = false) =>
      invoke<string>("git_patch", { project, path, from, scope, look: { ignoresSpace } }),
    /** Remembers every file. Null when the project is not in Git. */
    snapshot: () => snapshotOf(project),
    /** The files that changed during the replies, and are not as before them. */
    touched: (spans: Span[]) => invoke<Touched[]>("git_touched", { project, spans }),
    /** Returns a snapshot from just before, to take it back. */
    putBack: (files: Earlier[]) =>
      invoke<string>("git_put_back", { project, files: files.map(({ path, tree }) => ({ path, tree })) }),
  };
}
