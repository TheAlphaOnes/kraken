import { attachmentFromFile, toBase64 } from "./attachments";
import type { Setup } from "./agents/agents-store";
import {
  chatSubagents,
  closeReply,
  type Attachment,
  type Message,
  type Subagent,
  type UserMessage,
} from "./conversation";

/**
 * A chat on disk: one line about the chat, then one line per message. The first
 * line is enough to list a chat. Messages that wait for their turn come last.
 */

/** Where an agent keeps what was said in a chat. */
export interface AgentSession {
  /** The id of the agent. */
  agent: string;
  id: string;
}

/** What the agent looks at when nothing happens in the chat. It decides whether to act. */
export interface IdleRule {
  /** In the words of the user, with the condition. */
  text: string;
  minutes: number;
}

export interface ChatHeader {
  title: string;
  createdAt: number;
  updatedAt: number;
  /** Missing in chats of older versions. */
  setup?: Setup;
  /** Kept out of the list, and its messages are not read until it is opened. */
  archived?: boolean;
  /** The title of the chat that it was branched from. */
  branchOf?: string;
  session?: AgentSession;
  /** Where the agent works, when that is not the folder of the project. */
  worktree?: string;
  /** When the agent goes on by itself after a limit, in milliseconds. */
  goesOnAt?: number;
  idleRule?: IdleRule;
  /** So that the list shows them before the messages are read. */
  subagents: Subagent[];
}

interface SavedAttachment {
  id: string;
  name: string;
  path?: string;
  isFolder?: boolean;
  type?: string;
  /** Base64. */
  data?: string;
}

/** A larger file is remembered by its name only. */
const LARGEST_FILE = 10 * 1024 * 1024;

export async function writeChat(
  {
    title,
    createdAt,
    updatedAt,
    setup,
    archived,
    branchOf,
    session,
    worktree,
    goesOnAt,
    idleRule,
  }: Omit<ChatHeader, "subagents">,
  messages: readonly Message[],
  queue: readonly UserMessage[] = [],
): Promise<string> {
  // Only what the list shows. The work is in the messages.
  const subagents = chatSubagents(messages).map(({ parts: _, ...subagent }) => subagent);
  const header = {
    version: 1,
    title,
    createdAt,
    updatedAt,
    setup,
    archived,
    branchOf,
    session,
    worktree,
    goesOnAt,
    idleRule,
    subagents,
  };
  const waiting = (await Promise.all(queue.map(toSaved))).map((message) => ({ ...message, isWaiting: true }));
  const lines = [header, ...(await Promise.all(messages.map(toSaved))), ...waiting];
  return `${lines.map((line) => JSON.stringify(line)).join("\n")}\n`;
}

/** Rewrites only the first line, so a chat changes its header without reading its messages. */
export function replaceHeader(text: string, header: ChatHeader): string {
  const lines = text.split("\n");
  lines[0] = JSON.stringify({ version: 1, ...header });
  return lines.join("\n");
}

async function toSaved(message: Message): Promise<object> {
  // An open question cannot be answered any more after a restart.
  if (message.role === "agent") return { ...message, approvals: [] };
  return {
    ...message,
    attachments: await Promise.all(message.attachments.map(saveAttachment)),
  };
}

/** A chat is saved many times, and its files never change. */
const encoded = new WeakMap<File, Promise<string>>();

async function saveAttachment({ id, name, path, isFolder, file }: Attachment): Promise<SavedAttachment> {
  if (!file || file.size > LARGEST_FILE) return { id, name, path, isFolder };
  let data = encoded.get(file);
  if (!data) {
    data = toBase64(file);
    encoded.set(file, data);
  }
  return { id, name, path, type: file.type, data: await data };
}

export function readHeader(line: string | null): ChatHeader | null {
  try {
    const { title, createdAt, updatedAt, setup, archived, branchOf, session, worktree, goesOnAt, idleRule, subagents } =
      JSON.parse(line ?? "") as Partial<ChatHeader>;
    if (typeof title !== "string" || typeof createdAt !== "number" || typeof updatedAt !== "number") return null;
    return {
      title,
      createdAt,
      updatedAt,
      setup: isSetup(setup) ? setup : undefined,
      archived: archived === true,
      branchOf: typeof branchOf === "string" ? branchOf : undefined,
      session: typeof session?.agent === "string" && typeof session.id === "string" ? session : undefined,
      worktree: typeof worktree === "string" ? worktree : undefined,
      goesOnAt: typeof goesOnAt === "number" ? goesOnAt : undefined,
      idleRule: typeof idleRule?.text === "string" && Number(idleRule.minutes) >= 1 ? idleRule : undefined,
      subagents: Array.isArray(subagents) ? subagents.filter(isSubagent) : [],
    };
  } catch {
    return null; // The caller tells which chat it is.
  }
}

function isSetup(value: unknown): value is Setup {
  const { agent, model, mode } = (value ?? {}) as Partial<Setup>;
  const isModel = model === null || (typeof model?.id === "string" && typeof model.name === "string");
  return typeof agent === "string" && isModel && (mode === null || typeof mode === "string");
}

function isSubagent(value: unknown): value is Subagent {
  const { id, agent, task, status } = (value ?? {}) as Partial<Subagent>;
  return [id, agent, task, status].every((field) => typeof field === "string");
}

export function readMessages(text: string): { messages: Message[]; queue: UserMessage[] } {
  const [first, ...lines] = text.split("\n").filter(Boolean);
  const header = readHeader(first ?? null);
  if (!header) throw new Error("The file of this chat is damaged.");
  const messages: Message[] = [];
  const queue: UserMessage[] = [];
  for (const line of lines) {
    const { isWaiting, ...saved } = JSON.parse(line) as Message & { isWaiting?: boolean };
    const message = fromSaved(saved as Message, header.updatedAt);
    if (isWaiting && message.role === "user") queue.push(message);
    else messages.push(message);
  }
  return { messages, queue };
}

function fromSaved(message: Message, endedAt: number): Message {
  if (message.role === "user" && Array.isArray(message.content) && Array.isArray(message.attachments)) {
    return { ...message, attachments: message.attachments.map(loadAttachment) };
  }
  if (message.role === "agent" && Array.isArray(message.parts)) {
    // The app was closed in the middle of this reply.
    if (message.status === "working") message.status = "interrupted";
    closeReply(message, endedAt);
    return message;
  }
  throw new Error("The file of this chat is damaged.");
}

function loadAttachment({ id, name, path, isFolder, type, data }: SavedAttachment): Attachment {
  if (data === undefined) return { id, name, path, isFolder };
  const bytes = Uint8Array.from(atob(data), (character) => character.charCodeAt(0));
  return { ...attachmentFromFile(new File([bytes], name, { type })), id, path };
}
