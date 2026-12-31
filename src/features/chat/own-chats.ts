import { watch } from "vue";
import { useProjectStore } from "../project/project-store";
import { useAgentsStore } from "./agents/agents-store";
import type { ChatHeader } from "./chat-file";
import { mentionText, type Message, type Subagent, type UserMessage } from "./conversation";

const KEY = "kraken.own-chats";

interface Kept {
  /** Of the chats that this app wrote on this computer. */
  ids: string[];
  /** The projects from before there was a list, whose chats are not read yet. */
  pending: string[];
}

interface Content {
  messages: Message[];
  queue: UserMessage[];
}

/**
 * A project from elsewhere can bring chat files. So only a chat that this app wrote may act by itself or without
 * asking. The list is kept in the app, never in the project.
 */
export function useOwnChats() {
  const agents = useAgentsStore();
  const projects = useProjectStore();

  const ids = new Set<string>();
  const pending = new Set<string>();
  let isFirstStart = false;
  /** A list that cannot be read must not be written over. */
  let canWrite = true;

  function read(): void {
    let saved: string | null;
    try {
      saved = localStorage.getItem(KEY);
    } catch (reason) {
      canWrite = false;
      console.error("Could not read which chats are from this computer.", reason);
      return;
    }
    isFirstStart = saved === null;
    try {
      const kept = JSON.parse(saved ?? "null") as Kept | null;
      kept?.ids.forEach((id) => ids.add(id));
      kept?.pending.forEach((project) => pending.add(project));
    } catch (reason) {
      console.error("The list of chats from this computer is damaged.", reason);
    }
  }
  read();

  function write(): boolean {
    if (!canWrite) return false;
    try {
      localStorage.setItem(KEY, JSON.stringify({ ids: [...ids], pending: [...pending] } satisfies Kept));
      return true;
    } catch (reason) {
      console.error("Could not remember which chats are from this computer.", reason);
      return false;
    }
  }

  // At once, before the user can add a project.
  watch(
    () => projects.places,
    (places) => {
      if (!isFirstStart || places.length === 0) return;
      isFirstStart = false;
      places.forEach(({ path }) => pending.add(path));
      // Else every start would be the first one, also after a foreign project was added.
      if (!write()) pending.clear();
    },
    { immediate: true, flush: "sync" },
  );

  const withoutSession = ({ session: _, ...subagent }: Subagent): Subagent => subagent;

  return {
    /** The chats that a project from before the list has, when it is read for the first time. */
    adopt(project: string, chats: string[]): void {
      if (!pending.delete(project)) return;
      chats.forEach((id) => ids.add(id));
      write();
    },

    add(id: string): void {
      if (ids.has(id)) return;
      ids.add(id);
      write();
    },

    remove(id: string): void {
      if (ids.delete(id)) write();
    },

    /** One that is added again later is like any new one. */
    leave(project: string): void {
      if (pending.delete(project)) write();
    },

    headerOf(id: string, header: ChatHeader): ChatHeader {
      if (ids.has(id)) return header;
      // Only the user chooses one of their other accounts.
      const agent = agents.agentOf({ agent: header.setup?.agent.split("@")[0] ?? "" }).id;
      // What it says about the archive stays: it can only make the app archive less.
      return {
        ...header,
        // Without a mode every agent asks, also when the user's default for new chats does not.
        setup: { agent, model: null, mode: null },
        session: undefined,
        worktree: undefined,
        goesOnAt: undefined,
        idleRule: undefined,
        subagents: header.subagents.map(withoutSession),
      };
    },

    contentOf(id: string, content: Content): Content {
      if (ids.has(id)) return content;
      for (const message of content.messages) {
        if (message.role === "user") {
          // A tagged chat lets the agent read it, so only the user of this computer tags one.
          message.content = message.content.map((piece) =>
            typeof piece !== "string" && piece.kind === "chat" ? mentionText(piece) : piece,
          );
          continue;
        }
        // It would plan to go on by itself when the user changes the agent.
        delete message.limitedUntil;
        for (const part of message.parts) {
          // With its session, the agent could give a subagent more work in a session of the user.
          if (part.type === "subagents") part.agents = part.agents.map(withoutSession);
        }
      }
      // Waiting messages go out by themselves after the next reply.
      return { messages: content.messages, queue: [] };
    },
  };
}
