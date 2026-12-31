import { invoke } from "@tauri-apps/api/core";
import { filesOf, type Match, type TextFile, type Written } from "./api";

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
    /** For chats: a new first line, `kept` lines as they are, then `lines`. Only when the file is still that version. */
    append: (name: string, header: string, kept: number, lines: string, version: string) =>
      invoke<Written>("kraken_append", { project, name, header, kept, lines, version }),
    rename: (from: string, to: string) => invoke<void>("kraken_rename", { ...where, from, to }),
    trash: (name: string) => invoke<void>("kraken_trash", { ...where, name }),
  };
}

/** The pictures and other attached files of one chat, in a folder beside its file. */
export function chatFilesOf(project: string, chat: string) {
  const where = { project, chat };
  return {
    read: (file: string) => invoke<ArrayBuffer>("kraken_file_read", { ...where, file }),
    write: (file: string, bytes: Uint8Array) =>
      invoke<void>("kraken_file_write", bytes, {
        headers: { "kraken-file": new URLSearchParams({ ...where, file }).toString() },
      }),
    copy: (intoProject: string, intoChat: string) =>
      invoke<void>("kraken_files_copy", { ...where, intoProject, intoChat }),
    /** Where an image element gets it. A stored file never changes, so its name is its version. */
    address: (file: string) => filesOf(project).mediaAddress(`.kraken/chats/${chat}.files/${file}`, file),
  };
}

/** Mirrors `src-tauri/src/project/chat_space.rs`. */
export function chatSpaceOf(project: string) {
  return {
    /** Of all its chats with their files, in bytes. */
    size: () => invoke<number>("kraken_space", { project }),
    /** Whether messages wait in a chat for their turn. */
    waits: (chat: string) => invoke<boolean>("kraken_waits", { project, chat }),
    /** Makes its file smaller and returns by how many bytes. With `isDry` only tells that. */
    tidy: (chat: string, before: number | null, isDry = false) =>
      invoke<number>("kraken_tidy", { project, chat, before, isDry }),
  };
}

export const krakenSkills = (project: string) => invoke<KrakenSkill[]>("kraken_skills", { project });
