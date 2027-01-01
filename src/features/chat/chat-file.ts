import { attachmentFromFile, storeAttachment, toBase64, withPreview } from "./attachments";
import type { Setup } from "./agents/agents-store";
import {
  chatSubagents,
  closeReply,
  missedAnswers,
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
  /** When the app archived it by itself, in milliseconds. */
  archivedByItself?: number;
  /** When the user brought it back, which counts as activity. */
  restoredAt?: number;
  /** The app never archives it by itself. */
  keptFromArchive?: boolean;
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
  /** The name of its file in the folder of the chat. */
  stored?: string;
  /** Base64. In older chats, and when its file could not be written. */
  data?: string;
}

/** A larger file is remembered by its name only. */
export const LARGEST_FILE = 10 * 1024 * 1024;

/** The content of the files that are not stored, in base64. */
export type Inline = Map<File, string | undefined>;

/** Which chat a file is read from, to find its stored files. */
export interface Home {
  project: string;
  chat: string;
}

/** The content that a line has to carry, because it is not stored. */
const contentOf = ({ file }: Attachment): File | undefined => (file && file.size <= LARGEST_FILE ? file : undefined);

const attachmentsOf = (messages: readonly Message[]): Attachment[] =>
  messages.flatMap((message) => (message.role === "user" ? message.attachments : []));

/**
 * Writes the files of a chat beside it. What cannot be written comes back for the lines, and is tried again at
 * the next save. `messages` is asked each time, because more can come meanwhile. Nothing is awaited after the
 * last look, so the lines that are made next know all files.
 */
export async function storeFiles(
  { project, chat }: Home,
  messages: () => readonly Message[],
): Promise<{ inline: Inline; problem: string | null }> {
  const inline: Inline = new Map();
  let problem: string | null = null;
  for (;;) {
    const next = attachmentsOf(messages()).find((item) => {
      const content = contentOf(item);
      return content && !inline.has(content);
    });
    const file = next?.file;
    if (!next || !file) return { inline, problem };
    try {
      await storeAttachment(next, project, chat);
    } catch (reason) {
      problem = `Could not save “${next.name}” beside its chat. It is tried again at the next save. ${reason}`;
      // One that cannot be read either stays in memory, and the line has its name.
      inline.set(file, await toBase64(file).catch(() => undefined));
    }
  }
}

/** The header and one object for each line after it. */
export function chatLines(
  {
    title,
    createdAt,
    updatedAt,
    setup,
    archived,
    archivedByItself,
    restoredAt,
    keptFromArchive,
    branchOf,
    session,
    worktree,
    goesOnAt,
    idleRule,
  }: Omit<ChatHeader, "subagents">,
  messages: readonly Message[],
  queue: readonly UserMessage[],
  inline: Inline,
): object[] {
  // Only what the list shows. The work is in the messages.
  const subagents = chatSubagents(messages).map(({ parts: _, ...subagent }) => subagent);
  const header = {
    version: 1,
    title,
    createdAt,
    updatedAt,
    setup,
    archived,
    archivedByItself,
    restoredAt,
    keptFromArchive,
    branchOf,
    session,
    worktree,
    goesOnAt,
    idleRule,
    subagents,
  };
  const waiting = queue.map((message) => ({ ...toSaved(message, inline), isWaiting: true }));
  return [header, ...messages.map((message) => toSaved(message, inline)), ...waiting];
}

export const toText = (lines: readonly object[]): string => lines.map((line) => `${JSON.stringify(line)}\n`).join("");

/** A whole chat, with what is not stored inside it. */
export async function writeChat(header: Omit<ChatHeader, "subagents">, messages: readonly Message[]): Promise<string> {
  const inline: Inline = new Map();
  for (const item of attachmentsOf(messages)) {
    const file = contentOf(item);
    if (file) inline.set(file, await toBase64(file));
  }
  return toText(chatLines(header, messages, [], inline));
}

/** Rewrites only the first line, so a chat changes its header without reading its messages. */
export function replaceHeader(text: string, header: ChatHeader): string {
  const lines = text.split("\n");
  // What a newer version keeps there stays.
  lines[0] = JSON.stringify({ version: 1, ...(JSON.parse(lines[0] ?? "") as object), ...header });
  return lines.join("\n");
}

function toSaved(message: Message, inline: Inline): object {
  if (message.role === "agent") {
    // An open question cannot be answered any more after a restart, and this says so.
    return { ...message, parts: [...message.parts, ...missedAnswers(message.approvals)], approvals: [] };
  }
  return { ...message, attachments: message.attachments.map((item) => saveAttachment(item, inline)) };
}

function saveAttachment(
  { id, name, path, isFolder, file, stored, type, data }: Attachment,
  inline: Inline,
): SavedAttachment {
  if (stored) return { id, name, path, isFolder, type, stored };
  const content = file ? inline.get(file) : data;
  if (content === undefined) return { id, name, path, isFolder };
  return { id, name, path, isFolder, type: file?.type ?? type, data: content };
}

/** A project from elsewhere can name a time that cannot be shown, which would break the list. */
const asTime = (value: unknown): number | undefined =>
  typeof value === "number" && !Number.isNaN(new Date(value).getTime()) ? value : undefined;

export function readHeader(line: string | null): ChatHeader | null {
  try {
    const header = JSON.parse(line ?? "") as Partial<ChatHeader>;
    const { title, createdAt, updatedAt, setup, archived, branchOf, session, worktree, goesOnAt, idleRule, subagents } =
      header;
    const { archivedByItself, restoredAt, keptFromArchive } = header;
    if (typeof title !== "string" || typeof createdAt !== "number" || typeof updatedAt !== "number") return null;
    return {
      title,
      createdAt,
      updatedAt,
      setup: isSetup(setup) ? setup : undefined,
      archived: archived === true,
      archivedByItself: asTime(archivedByItself),
      restoredAt: asTime(restoredAt),
      keptFromArchive: keptFromArchive === true || undefined,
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

export function readMessages(text: string, home: Home): { messages: Message[]; queue: UserMessage[] } {
  const [first, ...lines] = text.split("\n").filter(Boolean);
  const header = readHeader(first ?? null);
  if (!header) throw new Error("The file of this chat is damaged.");
  const messages: Message[] = [];
  const queue: UserMessage[] = [];
  for (const line of lines) {
    const { isWaiting, ...saved } = JSON.parse(line) as Message & { isWaiting?: boolean };
    const message = fromSaved(saved as Message, header.updatedAt, home);
    if (isWaiting && message.role === "user") queue.push(message);
    else messages.push(message);
  }
  return { messages, queue };
}

function fromSaved(message: Message, endedAt: number, home: Home): Message {
  if (message.role === "user" && Array.isArray(message.content) && Array.isArray(message.attachments)) {
    return { ...message, attachments: message.attachments.map((item) => loadAttachment(item, home)) };
  }
  if (message.role === "agent" && Array.isArray(message.parts)) {
    // The app was closed in the middle of this reply.
    if (message.status === "working") message.status = "interrupted";
    closeReply(message, endedAt);
    return message;
  }
  throw new Error("The file of this chat is damaged.");
}

function loadAttachment({ id, name, path, isFolder, type, stored, data }: SavedAttachment, home: Home): Attachment {
  if (typeof stored === "string") return withPreview({ id, name, path, isFolder, type, stored, ...home });
  if (data === undefined) return { id, name, path, isFolder };
  try {
    const bytes = Uint8Array.from(atob(data), (character) => character.charCodeAt(0));
    return { ...attachmentFromFile(new File([bytes], name, { type })), id, path };
  } catch (reason) {
    console.error(`Could not read “${name}” in a chat.`, reason);
    return { id, name, path, isFolder, type, data };
  }
}
