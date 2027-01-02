import { computed, isReactive, reactive, toRaw, type ComputedRef } from "vue";

/** What a chat holds. Free of any agent, so that those can change. */

export interface Mention {
  /** Says what `id` refers to. For a drawing, a file or a project skill it is a path, for a chat its id, for an issue its page, for a tool server its name, for an app of KrakenCode its own id, for a passage its message. */
  kind: "terminal" | "drawing" | "file" | "skill" | "projectSkill" | "issue" | "server" | "app" | "chat" | "passage";
  id: string;
  label: string;
  /** What the menu says about it. Not kept in the message. */
  note?: string;
  /** Who answers in that chat, for its icon in the menu. Not kept in the message. */
  agent?: string;
  /** Offered in the menu only when letters match its title. Not kept in the message. */
  onlyWhenMatched?: boolean;
  /** What a terminal showed when the message was sent, what an app can do, a transcript of a tagged chat, or all of a passage. */
  text?: string;
  /** Who wrote a passage of this chat, and the words around it. */
  passage?: { from: "user" | "agent"; before: string; after: string };
}

export interface Attachment {
  id: string;
  name: string;
  /** Where the file is. Missing for pasted content. */
  path?: string;
  /** The agent gets its path and looks into it by itself. */
  isFolder?: boolean;
  /** The content, when it was picked or pasted, until it is stored beside its chat. */
  file?: File;
  /** The name of the stored content, among the files of the chat `chat` in the project `project`. */
  stored?: string;
  project?: string;
  chat?: string;
  /** The MIME type of the stored content. */
  type?: string;
  /** Base64 from a chat file that could not be read. Kept, so that saving loses nothing. */
  data?: string;
  /** Shown as a thumbnail when the file is an image. */
  previewUrl?: string;
}

/** Words of an agent, copied so that they stay when the reply is gone. */
export interface Reply {
  agent: string;
  text: string;
}

export interface UserMessage {
  id: string;
  role: "user";
  /** Text and mentions, in the order they were typed. */
  content: (string | Mention)[];
  /** The instruction chosen with a slash, such as "review". */
  command?: string;
  /** The app sent it, because the memory of the agent was nearly full. */
  isAutomatic?: boolean;
  /** What it answers, when the user chose a reply of the agent. */
  replyTo?: Reply;
  attachments: Attachment[];
  /** In milliseconds. Missing in chats from before it was kept. */
  sentAt?: number;
}

/** When work began and ended, in milliseconds. */
interface Timed {
  startedAt: number;
  endedAt?: number;
}

export interface ThinkingPart extends Timed {
  type: "thinking";
  text: string;
}

export type Step = ThinkingPart | ToolPart;
export type Part = { type: "text"; text: string } | Step | SubagentsPart | WrittenPart | AnswerPart | SummarizedPart;

/** What became of something that an agent asked. Allowing it once leaves none, because its step says that it ran. */
export interface AnswerPart {
  type: "answer";
  /** `missed` when the reply ended before the user answered. */
  result: "always" | "denied" | "answered" | "skipped" | "missed";
  /** Who asked, when it was not the agent of the chat. */
  agent?: string;
  /** What it wanted to do. Missing for a question. */
  kind?: ToolPart["kind"];
  /** The file, the command or the question. */
  target: string;
  /** The answer to a question. */
  words?: string;
}

/** From here on, the agent knows only a summary of what was said before. */
export interface SummarizedPart {
  type: "summarized";
  /** Why it could not. It still knows all then. */
  problem?: string;
  /** What its memory held before and after, when it told that. */
  tokens?: [number, number];
}

/** Somebody wrote to a subagent while it worked, and it read that here. */
export interface WrittenPart {
  type: "message";
  by: "user" | "agent";
  text: string;
}

export interface Subagent extends Timed {
  id: string;
  /** Who does it, such as "Claude". */
  agent: string;
  /** The id of its agent, when that is another one than the agent of the chat. */
  provider?: string;
  task: string;
  /** The ids that its agent told. Missing when it did not. */
  model?: string;
  effort?: string;
  /** The user gave it the work, and the agent does not wait for it. */
  isAssigned?: boolean;
  /** Where its agent keeps what was said. With it, it can get more work. */
  session?: string;
  status: "running" | "done" | "failed";
  /** What it did. Missing in chats from before it was kept. */
  parts?: Part[];
}

/** Agents that work at the same time. */
export interface SubagentsPart {
  type: "subagents";
  agents: Subagent[];
}

export interface ToolPart extends Timed {
  type: "tool";
  id: string;
  kind: "read" | "edit" | "search" | "run" | "ask";
  /** The file, the search or the command. */
  target: string;
  status: "running" | "done" | "failed";
  output?: string;
  /** The language of `output`, for highlighting. */
  language?: string;
  /** It had one, which was removed to keep the chat small. */
  isOutputRemoved?: boolean;
}

/** `option` is the id of an answer that the agent itself offered. */
export type Choice = "once" | "always" | "deny" | { option: string } | { answers: Answers };

/** What the user answered, by the id of the question. */
export type Answers = Record<string, string[]>;

/** The user chooses one of the options, or answers in their own words. */
export interface Asked {
  id: string;
  text: string;
  options: { name: string; description: string }[];
  /** More than one option can be right. */
  takesMany: boolean;
}

/** Something the agent may only do when the user agrees. It waits until then. */
export interface Approval {
  id: string;
  /** Who asks, when it is not the agent of the chat. */
  agent?: string;
  kind: ToolPart["kind"];
  target: string;
  /** What it would do, such as the changes of an edit. */
  output?: string;
  language?: string;
  /** What "always" means for this agent. Missing when it cannot be chosen. */
  always?: string;
  /** The answers of the agent itself, for a question that yes and no do not answer. */
  options?: { id: string; name: string }[];
  /** Not a wish but questions. */
  questions?: Asked[];
  answer: (choice: Choice) => void;
}

/** A step of the to-do list that an agent keeps while it works. */
export interface PlanStep {
  text: string;
  status: "pending" | "working" | "done";
}

/** What a reply did to the files, by snapshots of Git. */
export interface ChangedFiles {
  /** The folder where the agent worked. */
  place: string;
  before: string;
  /** Missing when the app closed in the middle of the reply. */
  after?: string;
  paths: string[];
  /** The names that renamed files had before. */
  renamed?: string[];
  /** Lines. Missing in chats from before they were kept. */
  added?: number;
  removed?: number;
}

export interface AgentMessage {
  id: string;
  role: "agent";
  /** Who answers, such as "Claude". */
  agent: string;
  parts: Part[];
  /** The questions that are still open. */
  approvals: Approval[];
  /** `stopped` is by the user. `interrupted` when the app closed during the reply. */
  status: "working" | "done" | "stopped" | "failed" | "interrupted";
  error?: string;
  /** The user's plan was used up. In milliseconds, when it starts again. */
  limitedUntil?: number;
  /** What the app does before the agent can begin. */
  preparing?: string;
  /** The agent makes room in its memory, and says nothing meanwhile. */
  isSummarizing?: boolean;
  /** In milliseconds. Missing in chats from before it was kept. */
  startedAt?: number;
  endedAt?: number;
  /** Missing outside of Git. */
  files?: ChangedFiles;
  /** The to-do list as it was last. Missing when the agent made none. */
  plan?: PlanStep[];
}

export type Message = UserMessage | AgentMessage;

/** A limit of the user's plan, which starts again after some time. */
export interface LimitWindow {
  id: string;
  /** Such as "5 hours". */
  name: string;
  /** In percent. */
  used: number;
  /** In milliseconds. */
  resetsAt: number | null;
  /** The agent does not answer until the reset. */
  isReached: boolean;
}

/** One step of an agent's reply, in the order it happens. */
export type AgentEvent =
  | { type: "text"; text: string }
  | { type: "thinking"; text: string }
  /** Comes again when more is known about the same tool. */
  | { type: "toolStart"; id: string; kind: ToolPart["kind"]; target: string }
  | {
      type: "toolEnd";
      id: string;
      failed?: boolean;
      output?: string;
      language?: string;
    }
  | { type: "subagentStart"; id: string; agent: string; task: string; provider?: string }
  /** The user gave this work to an agent. */
  | { type: "subagentAssigned"; id: string; agent: string; task: string; provider: string }
  | { type: "subagentSession"; id: string; session: string }
  /** The agent of the chat makes room in its memory, or is done with it. */
  | { type: "summarizing"; on: boolean }
  | SummarizedPart
  /** Only what is new. */
  | { type: "subagentSetup"; id: string; model?: string; effort?: string }
  | { type: "subagentEnd"; id: string; failed?: boolean }
  /** Text, thinking or a tool of a subagent. */
  | { type: "subagentWork"; id: string; work: AgentEvent }
  /** Only as the work of a subagent, which reads it now. */
  | WrittenPart
  | ({ type: "approval" } & Approval)
  /** The agent no longer needs the answer. */
  | { type: "approvalEnd"; id: string }
  /** Only subagents still work, so a next message need not wait. */
  | { type: "resting" }
  /** The agent has read the oldest message that was sent into its reply. */
  | { type: "steered" }
  /** It did not take that message after all. */
  | { type: "notSteered" }
  /** It gave back the message that the chat asked for, unread. */
  | { type: "takenBack" }
  /** The whole to-do list of the agent of the chat. */
  | { type: "plan"; steps: PlanStep[] }
  /** Where the agent keeps what was said. With it, the chat can go on later. */
  | { type: "session"; id: string }
  /** How full the memory of the model is, in tokens. */
  | { type: "context"; used: number; size: number | null }
  /** Only the limits that changed. */
  | { type: "limits"; windows: LimitWindow[] };

/** What a subagent does or asks. It can come after the end of the reply that started it. */
export function isOfSubagent(event: { type: string; agent?: string }): boolean {
  const { type, agent } = event;
  return type.startsWith("subagent") || type === "approvalEnd" || (type === "approval" && agent !== undefined);
}

/** Adds one event to a reply, in place. */
export function applyEvent(message: AgentMessage, event: AgentEvent, now: number): void {
  if (applyWork(message.parts, event, now)) return;
  const last = message.parts[message.parts.length - 1];
  switch (event.type) {
    case "subagentStart": {
      const { id, agent, task, provider } = event;
      // A subagent that runs again after its last turn keeps its row.
      const known = subagentsOf(message).find((subagent) => subagent.id === id);
      if (known) {
        known.status = "running";
        known.endedAt = undefined;
        known.task = task;
        return;
      }
      const started: Subagent = { id, agent, task, provider, status: "running", startedAt: now, parts: [] };
      if (last?.type === "subagents") last.agents.push(started);
      else message.parts.push({ type: "subagents", agents: [started] });
      return;
    }
    case "subagentAssigned": {
      const { id, agent, task, provider } = event;
      const isAssigned = true;
      const started: Subagent = { id, agent, task, provider, isAssigned, status: "running", startedAt: now, parts: [] };
      // It can come in the middle of a sentence, which goes on after it.
      const index = placeBeforeWords(message.parts);
      const before = message.parts[index - 1];
      if (before?.type === "subagents") before.agents.push(started);
      else message.parts.splice(index, 0, { type: "subagents", agents: [started] });
      return;
    }
    case "subagentSession": {
      const subagent = subagentsOf(message).find(({ id }) => id === event.id);
      if (subagent) subagent.session = event.session;
      return;
    }
    case "subagentSetup": {
      const { id, model, effort } = event;
      const subagent = subagentsOf(message).find((subagent) => subagent.id === id);
      if (subagent && model) subagent.model = model;
      if (subagent && effort) subagent.effort = effort;
      return;
    }
    case "subagentWork": {
      const subagent = subagentsOf(message).find(({ id }) => id === event.id);
      if (subagent) applyWork((subagent.parts ??= []), event.work, now);
      return;
    }
    case "subagentEnd": {
      const subagent = subagentsOf(message).find(({ id }) => id === event.id);
      if (!subagent) return;
      subagent.status = event.failed ? "failed" : "done";
      subagent.endedAt = now;
      closeParts(subagent.parts ?? [], now);
      return;
    }
    case "approval": {
      const { type: _, ...approval } = event;
      message.approvals.push(approval);
      return;
    }
    case "summarizing":
      message.isSummarizing = event.on || undefined;
      return;
    case "summarized":
      message.parts.push({ type: "summarized", problem: event.problem, tokens: event.tokens });
      return;
    case "plan":
      message.plan = event.steps;
      return;
    case "approvalEnd":
      closeApproval(message, event.id);
  }
}

/** From the end, where it nearly always is, and without the proxies of Vue. */
function findTool(parts: Part[], id: string): Part | undefined {
  const raw = toRaw(parts);
  for (let i = raw.length - 1; i >= 0; i--) {
    const part = raw[i];
    if (part.type === "tool" && part.id === id) return parts[i];
  }
}

/** Adds what a reply or a subagent did. False for any other event. */
function applyWork(parts: Part[], event: AgentEvent, now: number): boolean {
  const last = parts[parts.length - 1];
  if (last?.type === "thinking" && event.type !== "thinking") last.endedAt ??= now;
  switch (event.type) {
    case "text":
      if (last?.type === "text") last.text += event.text;
      else parts.push({ type: "text", text: event.text });
      return true;
    case "thinking":
      if (last?.type === "thinking") last.text += event.text;
      else
        parts.push({
          type: "thinking",
          text: event.text,
          startedAt: now,
        });
      return true;
    case "message":
      parts.push(event);
      return true;
    case "toolStart": {
      const known = findTool(parts, event.id);
      if (known?.type === "tool") {
        known.kind = event.kind;
        known.target = event.target;
        return true;
      }
      parts.push({
        type: "tool",
        id: event.id,
        kind: event.kind,
        target: event.target,
        status: "running",
        startedAt: now,
      });
      return true;
    }
    case "toolEnd": {
      const tool = findTool(parts, event.id);
      if (tool?.type !== "tool") return true;
      tool.status = event.failed ? "failed" : "done";
      tool.endedAt = now;
      tool.output = event.output;
      tool.language = event.language;
      return true;
    }
    default:
      return false;
  }
}

export function closeApproval(message: AgentMessage, id: string): void {
  message.approvals = message.approvals.filter((approval) => approval.id !== id);
}

/** Where something goes that can come in the middle of a sentence, which goes on after it. */
function placeBeforeWords(parts: readonly Part[]): number {
  const last = parts[parts.length - 1];
  return parts.length - (last?.type === "text" || last?.type === "thinking" ? 1 : 0);
}

/** Keeps what the user answered, in the place where the agent asked. */
export function noteAnswer(message: AgentMessage, approval: Approval, choice: Choice): void {
  // What the agent of the chat asks follows its words. Only a subagent asks in the middle of them.
  const index = approval.agent === undefined ? message.parts.length : placeBeforeWords(message.parts);
  message.parts.splice(index, 0, ...answersTo(approval, choice));
}

function answersTo({ agent, kind, target, options, questions }: Approval, choice: Choice): AnswerPart[] {
  const part = { type: "answer" as const, agent };
  if (questions) {
    const answers = typeof choice === "object" && "answers" in choice ? choice.answers : {};
    return questions.map(({ id, text }) => {
      const words = (answers[id] ?? []).join(", ");
      return { ...part, result: words ? "answered" : "skipped", target: text, words: words || undefined };
    });
  }
  if (typeof choice === "object") {
    const words = "option" in choice ? options?.find(({ id }) => id === choice.option)?.name : undefined;
    return words ? [{ ...part, result: "answered", target, words }] : [];
  }
  return choice === "once" ? [] : [{ ...part, result: choice === "deny" ? "denied" : "always", kind, target }];
}

/** What is still open in a reply, as it reads once nobody can answer it any more. */
export const missedAnswers = (approvals: readonly Approval[]): AnswerPart[] =>
  approvals.flatMap(({ agent, kind, target, options, questions }) => {
    const part = { type: "answer" as const, result: "missed" as const, agent };
    if (questions) return questions.map(({ text }) => ({ ...part, target: text }));
    return [{ ...part, kind: options ? undefined : kind, target }];
  });

/** Gives up what the agent itself asked. What its subagents ask stays open. */
export function missAnswers(message: AgentMessage): void {
  const own = message.approvals.filter(({ agent }) => agent === undefined);
  if (own.length === 0) return;
  message.approvals = message.approvals.filter(({ agent }) => agent !== undefined);
  message.parts.push(...missedAnswers(own));
}

/** Every subagent of a chat, the first one first. The last work stands for one that worked in several replies. */
export function chatSubagents(messages: readonly Message[]): Subagent[] {
  const all = messages.flatMap((message) => (message.role === "agent" ? subagentsOf(message) : []));
  return [...new Map(all.map((subagent) => [subagent.id, subagent])).values()];
}

/** One that goes on has a new id each time, but the same session. */
const threadKey = ({ id, provider, session }: Subagent) => (provider && session) || id;

/** Each subagent once, as it is now, under the name of its first work. */
export function latestTurns(all: readonly Subagent[]): Subagent[] {
  const threads = new Map<string, Subagent>();
  for (const turn of all) {
    const key = threadKey(turn);
    const first = threads.get(key);
    threads.set(key, first ? { ...turn, task: first.task } : turn);
  }
  return [...threads.values()];
}

/** All that one subagent did, by the id of any of its turns. */
export function turnsOf(all: readonly Subagent[], id: string): Subagent[] {
  const one = all.find((turn) => turn.id === id);
  return one ? all.filter((turn) => threadKey(turn) === threadKey(one)) : [];
}

function findSubagents(message: AgentMessage): Subagent[] {
  return message.parts.flatMap((part) => (part.type === "subagents" ? part.agents : []));
}

const knownSubagents = new WeakMap<AgentMessage, ComputedRef<Subagent[]>>();

/**
 * Kept for each message until its parts change. A long chat has ten thousands of steps, and the lists ask for its
 * subagents again and again while an agent writes.
 */
function subagentsOf(message: AgentMessage): Subagent[] {
  // Nobody would tell that this one changed.
  if (!isReactive(message)) return findSubagents(message);
  const raw = toRaw(message);
  let known = knownSubagents.get(raw);
  if (!known) {
    known = computed((before?: Subagent[]) => {
      const now = findSubagents(message);
      // The same list, so that what shows it does not draw again for each new step.
      const isSame = before?.length === now.length && now.every((subagent, i) => subagent === before[i]);
      return isSame ? before : now;
    });
    knownSubagents.set(raw, known);
  }
  return known.value;
}

/** Whether such a tool runs. Without an id, whether any does. */
export function hasRunningTool(message: Message, id?: string): boolean {
  if (message.role !== "agent") return false;
  // Asked for each tool, over all steps of a long chat. Nothing is drawn from it, so Vue need not follow each step.
  return toRaw(message).parts.some(
    (part) => part.type === "tool" && part.status === "running" && (id === undefined || part.id === id),
  );
}

/** Whether such a subagent works. Without an id, whether any does. */
export function hasRunning(message: Message, id?: string): boolean {
  if (message.role !== "agent") return false;
  return subagentsOf(message).some((agent) => agent.status === "running" && (id === undefined || agent.id === id));
}

/** Ends what the agent itself did, for any reason. Its subagents go on, and what they ask stays open. */
export function endReply(message: AgentMessage, now: number): void {
  missAnswers(message);
  message.isSummarizing = undefined;
  closeParts(message.parts, now);
}

/** Ends all that is still open in a reply, because its agent is gone. */
export function closeReply(message: AgentMessage, now: number): void {
  endReply(message, now);
  message.parts.push(...missedAnswers(message.approvals));
  message.approvals = [];
  for (const subagent of subagentsOf(message)) {
    if (subagent.status === "running") subagent.status = "failed";
    subagent.endedAt ??= now;
    closeParts(subagent.parts ?? [], now);
  }
}

function closeParts(parts: Part[], now: number): void {
  for (const part of parts) {
    if (part.type === "thinking") part.endedAt ??= now;
    if (part.type !== "tool") continue;
    if (part.status === "running") part.status = "failed";
    part.endedAt ??= now;
  }
}

/** A piece of a reply as it is shown. Steps in a row are one piece. */
export type Block = Exclude<Part, Step> | { type: "work"; steps: Step[] };

export function toBlocks(parts: readonly Part[]): Block[] {
  const blocks: Block[] = [];
  // Parts only come or go, and keep their type. So Vue follows their number, and not each of thousands.
  const isFollowed = isReactive(parts) && parts.length > 0;
  for (const raw of toRaw(parts)) {
    const part = isFollowed ? reactive(raw) : raw;
    const last = blocks[blocks.length - 1];
    if (raw.type !== "thinking" && raw.type !== "tool") blocks.push(part as Exclude<Part, Step>);
    else if (last?.type === "work") last.steps.push(part as Step);
    else blocks.push({ type: "work", steps: [part as Step] });
  }
  return blocks;
}

/**
 * To read a step without Vue following it once it has ended, because it then stays as it is. A reply can have
 * thousands, and following all of them made each new step slower than the one before.
 */
export function settled<T extends Timed>(step: T): T {
  const raw = toRaw(step);
  return raw.endedAt ? raw : step;
}

/** The lines that a diff adds and removes. */
export function countLines(diff: string): { added: number; removed: number } {
  const count = (mark: RegExp) => diff.match(mark)?.length ?? 0;
  return { added: count(/^\+(?!\+\+ )/gm), removed: count(/^-(?!-- )/gm) };
}

/** Whole seconds from the first start to the last end, or until now. */
export function secondsOf(work: readonly Timed[], now: number): number {
  let [start, end] = [Infinity, -Infinity];
  for (const one of work) {
    const { startedAt, endedAt } = settled(one);
    start = Math.min(start, startedAt);
    end = Math.max(end, endedAt ?? now);
  }
  return Math.max(1, Math.round((end - start) / 1000));
}

/** What each kind of step did, so many times. */
const DONE_WORDS = {
  run: (count: number) => `ran ${counted(count, "command")}`,
  read: (count: number) => `read ${counted(count, "file")}`,
  page: (count: number) => `read ${counted(count, "page")}`,
  search: (count: number) => (count === 1 ? "searched once" : `searched ${count} times`),
  ask: (count: number) => `asked ${counted(count, "question")}`,
};
const MOST_KINDS = 3;

const counted = (count: number, name: string) => `${count} ${name}${count === 1 ? "" : "s"}`;
const isPage = (target: string) => /^https?:\/\//.test(target);

/** What a group of steps does now, or what it did. Finished edits have rows of their own. */
export function workLabel(steps: readonly Step[], isRunning: boolean): string {
  const current = isRunning ? steps.filter((step) => !settled(step).endedAt).pop() : undefined;
  if (current?.type === "thinking") return "Thinking";
  if (current) return `${TOOL_LABELS[current.kind].running} ${current.target}`;

  const done = new Map<keyof typeof DONE_WORDS, Set<string | number>>();
  for (const [i, one] of steps.entries()) {
    const step = settled(one);
    if (step.type !== "tool" || step.kind === "edit") continue;
    const kind = step.kind === "read" && isPage(step.target) ? "page" : step.kind;
    const targets = done.get(kind) ?? new Set();
    // A long file is read in parts, and is still one file.
    done.set(kind, targets.add(step.kind === "read" ? step.target : i));
  }
  if (done.size === 0) return "Thought";
  const words = [...done].slice(0, MOST_KINDS).map(([kind, { size }]) => DONE_WORDS[kind](size));
  const text = `${words.join(", ")}${done.size > MOST_KINDS ? " and more" : ""}`;
  return text[0].toUpperCase() + text.slice(1);
}

/** The one file of the project that a step read or wrote. Null for a page, several files or one elsewhere. */
export function fileOf({ kind, status, target }: ToolPart): string | null {
  if (status !== "done" || (kind !== "read" && kind !== "edit")) return null;
  return !target || isPage(target) || /^([/~\\]|[a-z]:[\\/])|, |\n/i.test(target) ? null : target;
}

/** How the loader moves. */
export type Rhythm = "think" | "write" | "work" | "wait";

/** More than any row shows. Past it a long line stays the same, and is not laid out again with each word. */
const LONGEST_LINE = 300;

/** The start of the last line that has words, without the marks of Markdown. */
export function lastLine(text: string): string {
  const words = text.trimEnd();
  const start = words.lastIndexOf("\n") + 1;
  return words
    .slice(start, start + LONGEST_LINE)
    .replace(/[*`#]/g, "")
    .trim();
}

/** What a tool that runs now does, such as "Reading src/auth.ts". Empty between two of them. */
export function runningStep(parts: readonly Part[] = []): string {
  const last = parts[parts.length - 1];
  return last?.type === "tool" && last.status === "running" ? `${TOOL_LABELS[last.kind].running} ${last.target}` : "";
}

const WISHES: Record<Approval["kind"], string> = {
  read: "read",
  edit: "change",
  search: "search for",
  run: "run",
  ask: "ask",
};

/** What an agent asks for, such as "wants to run". */
export const wishOf = ({ options, kind }: Approval) => (options ? "asks" : `wants to ${WISHES[kind]}`);

/** What became of a wish, such as "Denied running". A question has other words. */
export function answerLabel({ result, kind }: AnswerPart): string {
  const does = kind ? ` ${TOOL_LABELS[kind].running.toLowerCase()}` : "";
  if (result === "always") return `Always allowed${does}`;
  if (result === "denied") return `Denied${does}`;
  if (result === "skipped") return "Skipped:";
  return result === "missed" ? `Not answered${kind ? `: ${WISHES[kind]}` : ":"}` : "";
}

/** The reply that the agent of a chat works on. */
export function replyAtWork(messages: readonly Message[]): AgentMessage | undefined {
  const last = messages[messages.length - 1];
  return last?.role === "agent" && last.status === "working" ? last : undefined;
}

/** How the loader of a reply moves. Unlike `currentWork`, it does not read the words, which change all the time. */
export function rhythmOf(message: AgentMessage): Rhythm {
  if (message.approvals.length > 0) return "wait";
  if (message.isSummarizing) return "work";
  if (subagentsOf(message).some(({ status, isAssigned }) => status === "running" && !isAssigned)) return "work";
  const last = message.parts[message.parts.length - 1];
  if (last?.type === "tool" && last.status === "running") return "work";
  return last?.type === "text" ? "write" : "think";
}

/** What the agent does right now, for one line. */
export function currentWork(message: AgentMessage): {
  label: string;
  detail: string;
  rhythm: Rhythm;
} {
  const rhythm = rhythmOf(message);
  if (rhythm === "wait") return { label: "Waiting for your answer", detail: "", rhythm };
  if (message.isSummarizing) {
    return { label: "Summarizing its memory", detail: "This can take a few minutes. The chat stays as it is.", rhythm };
  }
  const running = subagentsOf(message).filter(({ status, isAssigned }) => status === "running" && !isAssigned);
  if (running.length > 0) {
    const count = `${running.length} subagent${running.length === 1 ? "" : "s"}`;
    return {
      label: `Waiting on ${count}`,
      detail: running.map(({ task }) => task).join(", "),
      rhythm,
    };
  }
  const last = message.parts[message.parts.length - 1];
  if (last?.type === "tool" && last.status === "running") {
    return { label: TOOL_LABELS[last.kind].running, detail: last.target, rhythm };
  }
  if (last?.type === "thinking") return { label: "Thinking", detail: lastLine(last.text), rhythm };
  if (last?.type === "text") return { label: "Writing", detail: "", rhythm };
  return { label: message.preparing ?? "Working", detail: "", rhythm };
}

export const TOOL_LABELS: Record<ToolPart["kind"], { running: string; done: string }> = {
  read: { running: "Reading", done: "Read" },
  edit: { running: "Editing", done: "Edited" },
  search: { running: "Searching for", done: "Searched for" },
  run: { running: "Running", done: "Ran" },
  ask: { running: "Asking", done: "Asked" },
};

/** Names a chat after its first message. */
export function chatTitle(messages: readonly Message[]): string {
  const first = messages.find((message) => message.role === "user");
  if (!first) return "";
  const line = messageText(first).trim().split("\n")[0];
  return line || first.attachments[0]?.name || "New chat";
}

/** How many of the last messages tell what a chat is about now, and how much of each one. */
const TOLD_MESSAGES = 10;
const TOLD_LENGTH = 700;

/** The first message and the last ones, cut short: enough to name a chat. */
export function gistOf(messages: readonly Message[]): string {
  const last = messages.slice(1).slice(-TOLD_MESSAGES);
  return [...messages.slice(0, 1), ...last]
    .map((message) => [message.role, message.role === "user" ? messageText(message) : replyText(message)])
    .filter(([, text]) => text.trim())
    .map(([role, text]) => `${role === "user" ? "User" : "Agent"}: ${text.trim().slice(0, TOLD_LENGTH)}`)
    .join("\n\n");
}

/** As the user typed it. */
export function mentionText({ kind, label }: Mention): string {
  if (kind === "passage") return `“${label}”`;
  return `${kind === "skill" || kind === "projectSkill" ? "$" : "@"}${label}`;
}

export function messageText(message: UserMessage): string {
  const text = message.content.map((piece) => (typeof piece === "string" ? piece : mentionText(piece))).join("");
  return message.command ? `/${message.command} ${text}`.trim() : text;
}

/** The text of a reply, for the clipboard. */
export function replyText(message: AgentMessage): string {
  return message.parts.flatMap((part) => (part.type === "text" ? [part.text.trim()] : [])).join("\n\n");
}
