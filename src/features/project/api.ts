import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import type { TextQuery } from "../../ui/SearchOptions.vue";

/** Mirrors `src-tauri/src/project`. A project is named by the full path of its folder. */

export interface ProjectInfo {
  name: string;
  path: string;
  /** The folder was moved or deleted. */
  isMissing: boolean;
  /** The folder of the app for the chats without a project. */
  isHome: boolean;
}

/** Mirrors `src-tauri/src/project/begin.rs`: where a new project can go. */
export interface Place {
  path: string;
  name: string;
  /** The path as the user knows it, such as `~/Code`. */
  shown: string;
}

/** Mirrors `src-tauri/src/project/trust.rs`: something that starts together with an agent. */
export interface Starts {
  /** The file that asks for it. */
  file: string;
  /** A command, an address or a name. */
  what: string;
}

export interface Entry {
  name: string;
  path: string;
  isFolder: boolean;
}

/** Mirrors `src-tauri/src/project/search.rs`. */
export interface Match {
  /** From 1. */
  line: number;
  column: number;
  length: number;
  /** The line around it, shortened. */
  before: string;
  found: string;
  after: string;
}

export interface Found {
  files: { path: string; matches: Match[] }[];
  /** There is more than what is listed. */
  isCut: boolean;
}

export interface TextFile {
  text: string;
  /** Changes when the file does. */
  version: string;
}

/** Mirrors `src-tauri/src/project/media.rs`. */
export interface Media {
  /** Changes when the file does. */
  version: string;
  size: number;
}

export type Written = { type: "saved"; version: string; size: number } | { type: "changed" };

/** Mirrors `src-tauri/src/project/github.rs`. */
export interface Repository {
  /** With its owner, such as `owner/name`. */
  name: string;
  description: string;
  isPrivate: boolean;
  /** Such as `2026-01-31T12:00:00Z`. Empty when nothing is in it. */
  pushedAt: string;
}

/** Mirrors `src-tauri/src/project/clone.rs`. */
export type ClonePhase = "running" | "done" | "failed" | "cancelled";
export type CloneStage = "connecting" | "counting" | "receiving" | "resolving" | "checkout";

export interface CloneSnapshot {
  id: string;
  address: string;
  name: string;
  destination: string;
  phase: ClonePhase;
  stage: CloneStage;
  percent: number | null;
  detail: string | null;
  stalled: boolean;
  error: string | null;
  startedAt: number;
  endedAt: number | null;
}

export const projectApi = {
  list: () => invoke<{ projects: ProjectInfo[]; open: string | null; problem: string | null }>("project_list"),
  /** Asks for a folder and adds it to the list. Null after a cancel. */
  choose: () => invoke<ProjectInfo | null>("project_choose"),
  /** The last chosen place first. */
  places: () => invoke<Place[]>("project_places"),
  /** Asks for another place. Null after a cancel. */
  choosePlace: () => invoke<Place | null>("project_choose_place"),
  /** Makes the folder in one of the places. `problem` tells why it has no Git. */
  begin: (place: string, name: string, withGit: boolean) =>
    invoke<{ project: ProjectInfo; problem: string | null }>("project_begin", { place, name, withGit }),
  /** Those of the user on GitHub, the last changed first. Null without its program or a login. */
  repositories: () => invoke<Repository[] | null>("github_repositories"),
  /** Asks where, then starts the clone. Null after a cancel. */
  cloneStart: (address: string) => invoke<CloneSnapshot | null>("project_clone_start", { address }),
  cloneCancel: (id: string) => invoke<boolean>("project_clone_cancel", { id }),
  cloneRetry: (id: string) => invoke<CloneSnapshot>("project_clone_retry", { id }),
  cloneList: () => invoke<CloneSnapshot[]>("project_clone_list"),
  cloneDiscard: (id: string) => invoke<void>("project_clone_discard", { id }),
  onClones: (handler: (clones: CloneSnapshot[]) => void) =>
    listen<CloneSnapshot[]>("clone-changed", ({ payload }) => handler(payload)),
  open: (project: string) => invoke<void>("project_open", { project }),
  /** Watches the worktree of the chat in front too, or none. */
  enter: (worktree: string | null) => invoke<void>("project_enter", { worktree }),
  /** Null when the user trusts the folder. Else what is known to start in it. */
  doubts: (project: string) => invoke<Starts[] | null>("project_doubts", { project }),
  trust: (project: string) => invoke<void>("project_trust", { project }),
  /** Takes it out of the list. The files stay. */
  remove: (project: string) => invoke<void>("project_remove", { project }),
  /** Takes a full path. */
  reveal: (fullPath: string) => revealItemInDir(fullPath),
  /** Only the open project and its worktree in front are watched. */
  onChange: (handler: (project: string) => void) =>
    listen<string>("project-changed", ({ payload }) => handler(payload)),
};

/** The files of one project. Their paths start at its folder. */
export function filesOf(project: string) {
  return {
    entries: (folder: string) => invoke<Entry[]>("project_entries", { project, folder }),
    all: () => invoke<string[]>("project_files", { project }),
    read: (path: string) => invoke<TextFile>("project_read", { project, path }),
    /** An address that an image element can show. */
    picture: (path: string) => invoke<string>("project_picture", { project, path }),
    /** Whether a picture, a film or a sound is there. */
    media: (path: string) => invoke<Media>("project_media", { project, path }),
    /** Where an image element or a player gets it. */
    mediaAddress: (path: string, version: string) =>
      `${convertFileSrc("", "kraken-media")}?${new URLSearchParams({ project, path, version })}`,
    /** A new search ends the one before, which then finds only a part. */
    search: (query: TextQuery) => invoke<Found>("project_search", { project, query }),
    /** With a version, saves only when the file is still that version. */
    write: (path: string, text: string, version: string | null) =>
      invoke<Written>("project_write", { project, path, text, version }),
    create: (path: string, isFolder: boolean) => invoke<void>("project_create", { project, path, isFolder }),
    rename: (from: string, to: string) => invoke<void>("project_rename", { project, from, to }),
    /** Returns the path of the copy. */
    duplicate: (path: string) => invoke<string>("project_duplicate", { project, path }),
    trash: (path: string) => invoke<void>("project_trash", { project, path }),
  };
}
