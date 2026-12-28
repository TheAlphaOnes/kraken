/** Which files an edited message can undo without taking the work of another chat with it. */
import type { Touched } from "../project/git-api";
import type { Chat } from "./chats-store";
import type { AgentMessage, Message, Part } from "./conversation";

export interface Undoable {
  /** As far as can be told, no other chat changed them. */
  safe: Touched[];
  shared: Touched[];
  /** The titles of the other chats that may have changed the shared ones. */
  by: string[];
  /** Chats of which it cannot be told what they changed, so that no file is safe. */
  unread: string[];
  /** Chats whose agent works in the folder now, so that the files are still changing. */
  busy: string[];
}

/** What the user chose to make as it was. `shared` only when they chose it knowing that another chat changed it. */
export interface Undo {
  files: Touched[];
  shared: Touched[];
}

export const NOTHING: Undo = { files: [], shared: [] };

/** One spelling for a file, so that a project inside another one finds the same files. */
export function wholePath(folder: string, path: string): string {
  const slashed = path.replace(/\\/g, "/");
  if (/^(\/|[a-z]:)/i.test(slashed)) return slashed;
  return `${folder.replace(/\\/g, "/").replace(/\/$/, "")}/${slashed}`;
}

/** Whether two folders can hold the same files. */
export function overlaps(one: string, other: string): boolean {
  const [a, b] = [wholePath(one, ""), wholePath(other, "")];
  return a.startsWith(b) || b.startsWith(a);
}

/** When a chat file was written last, from its version (`version` in `files.rs`). */
export const savedAt = (version: string): number => Number.parseInt(version, 10) / 1e6 || Infinity;

/**
 * The files that a chat may have changed since a time, by whole path. Null when
 * that cannot be told for `folder`. `copied` are replies that are also in the
 * chat that asks, and `saved` is when its file was written last.
 */
export function changedSince(
  chat: Pick<Chat, "messages" | "project" | "worktree">,
  folder: string,
  since: number,
  copied: ReadonlySet<string>,
  saved: number,
): Set<string> | null {
  const paths = new Set<string>();
  for (const [index, message] of chat.messages.entries()) {
    if (message.role !== "agent" || copied.has(message.id)) continue;
    if (endOf(message, chat.messages[index + 1], saved) < since) continue;
    const { files } = message;
    // It was cut off, so what it changed last is not known.
    if (files && !files.after && message.status !== "working" && overlaps(files.place, folder)) return null;
    const place = files?.place ?? chat.worktree ?? chat.project;
    if (files) {
      if (!Array.isArray(files.paths)) return null;
      for (const path of [...files.paths, ...(files.renamed ?? [])]) paths.add(wholePath(place, path));
    }
    // A subagent can edit after the reply took its last look at the files.
    for (const target of editsOf(message.parts)) paths.add(wholePath(place, target));
  }
  return paths;
}

/**
 * A subagent can end long after its reply. A reply that was cut off ended before
 * what came next, or before its chat was written for the last time.
 */
function endOf({ status, endedAt, parts }: AgentMessage, next: Message | undefined, saved: number): number {
  if (status === "working") return Infinity;
  const nextAt = next?.role === "user" ? next.sentAt : next?.startedAt;
  const end = endedAt ?? nextAt ?? saved;
  const subagents = parts.flatMap((part) => (part.type === "subagents" ? part.agents : []));
  return Math.max(end, ...subagents.map((one) => (one.status === "running" ? Infinity : (one.endedAt ?? end))));
}

function editsOf(parts: Part[]): string[] {
  return parts.flatMap((part) => {
    if (part.type === "subagents") return part.agents.flatMap((subagent) => editsOf(subagent.parts ?? []));
    return part.type === "tool" && part.kind === "edit" ? part.target.split(/, |\n/).filter(Boolean) : [];
  });
}
