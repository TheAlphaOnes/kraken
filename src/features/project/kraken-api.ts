import { invoke } from "@tauri-apps/api/core";
import type { Match, TextFile, Written } from "./api";

/** Mirrors `src-tauri/src/project/kraken.rs`: the `.kraken` folder of a project. */

export type Shelf = "chats" | "drawings" | "notes";

export interface KrakenItem {
  /** The file name without its ending. */
  name: string;
  version: string;
  /** Only for chats. */
  firstLine: string | null;
}

export interface KrakenSkill {
  id: string;
  description: string;
  /** From the project folder. */
  path: string;
}

/** Mirrors `Said` in `src-tauri/src/project/search.rs`: the last place in a chat with some words. */
export interface Said {
  /** The name of its file. */
  chat: string;
  match: Match;
}

/** Looks in the messages of all chats of these projects. A new search ends the one before. */
export const searchChats = (folders: string[], text: string) => invoke<Said[]>("kraken_search", { folders, text });

export function krakenOf(project: string, shelf: Shelf) {
  const where = { project, shelf };
  return {
    list: () => invoke<KrakenItem[]>("kraken_list", where),
    read: (name: string) => invoke<TextFile>("kraken_read", { ...where, name }),
    /** With a version, saves only when the file is still that version. */
    write: (name: string, text: string, version: string | null = null) =>
      invoke<Written>("kraken_write", { ...where, name, text, version }),
    rename: (from: string, to: string) => invoke<void>("kraken_rename", { ...where, from, to }),
    trash: (name: string) => invoke<void>("kraken_trash", { ...where, name }),
  };
}

export const krakenSkills = (project: string) => invoke<KrakenSkill[]>("kraken_skills", { project });
