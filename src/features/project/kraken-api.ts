import { invoke } from "@tauri-apps/api/core";
import type { TextFile, Written } from "./api";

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
