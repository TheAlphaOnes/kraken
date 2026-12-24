import { invoke } from "@tauri-apps/api/core";

/** Mirrors `src-tauri/src/project/git.rs`. */

type ChangeKind = "added" | "changed" | "removed";

/** A file that is not as in the last commit. */
export interface Change {
  path: string;
  kind: ChangeKind;
  /** Lines. Null for a file that is large or not text. */
  added: number | null;
  removed: number | null;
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

export function gitOf(project: string) {
  return {
    /** Null when the project is not in Git. */
    changes: () => invoke<Change[] | null>("git_changes", { project }),
    /** Empty for a file that is large or not text. */
    patch: (path: string) => invoke<string>("git_patch", { project, path }),
    /** Remembers every file. Null when the project is not in Git. */
    snapshot: () => invoke<string | null>("git_snapshot", { project }),
    /** The files that changed during the replies, and are not as before them. */
    touched: (spans: Span[]) => invoke<Touched[]>("git_touched", { project, spans }),
    /** Returns a snapshot from just before, to take it back. */
    putBack: (files: Earlier[]) =>
      invoke<string>("git_put_back", { project, files: files.map(({ path, tree }) => ({ path, tree })) }),
  };
}
