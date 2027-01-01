import { defineStore, storeToRefs } from "pinia";
import { computed, reactive, shallowReactive, shallowRef, toRaw, watch } from "vue";
import { beforeLeaving } from "../../lib/leaving";
import { notify, showCount } from "../../lib/notify";
import { useSettingsStore } from "../../lib/settings";
import { chatFilesOf, krakenOf } from "../project/kraken-api";
import { gitOf, sumOf } from "../project/git-api";
import { useProjectStore } from "../project/project-store";
import type { Agent, AppReply, BackgroundTask, Connection, Listener, PastSession } from "./agents/agent";
import { useAgentsStore, type Setup } from "./agents/agents-store";
import { agentApi } from "./agents/api";
import { useLimitsStore } from "./agents/limits-store";
import { releasePreview, relocate } from "./attachments";
import {
  LARGEST_FILE,
  chatLines,
  readHeader,
  readMessages,
  replaceHeader,
  storeFiles,
  writeChat,
  type AgentSession,
  type IdleRule,
} from "./chat-file";
import { saveLines, type LastSave } from "./chat-save";
import { useDraftStore } from "./composer/draft-store";
import { useOwnChats } from "./own-chats";
import { recalledMessages } from "./recall";
import { changedSince, overlaps, savedAt, wholePath, type Undo, type Undoable } from "./undo";
import { useWorktreesStore } from "./worktrees-store";
import {
  applyEvent,
  chatSubagents,
  chatTitle,
  gistOf,
  closeApproval,
  missAnswers,
  noteAnswer,
  closeReply,
  endReply,
  hasRunning,
  hasRunningTool,
  isOfSubagent,
  latestTurns,
  messageText,
  type AgentEvent,
  type AgentMessage,
  type Approval,
  type ChangedFiles,
  type Choice,
  type Message,
  turnsOf,
  type Subagent,
  type UserMessage,
  type Mention,
} from "./conversation";

export type Draft = Omit<UserMessage, "id" | "role">;

export interface Chat {
  /** Also the name of its file. */
  id: string;
  /** The path of the project it belongs to. */
  project: string;
  title: string;
  createdAt: number;
  updatedAt: number;
  messages: Message[];
  /** Sent while the agent worked. Each one goes out when the reply before it is done. */
  queue: UserMessage[];
  /** The ids of those that the agent has, and reads as soon as it can. */
  steering: string[];
  /** Who answers, with which model, effort and mode. */
  setup: Setup;
  /** Those of the file, until its messages are read. */
  savedSubagents: Subagent[];
  /** The ids of those that left the list, because they are done. Their work stays in the messages. */
  cleared: string[];
  /** The messages of an older chat are read when it is opened. */
  isLoaded: boolean;
  /** There is a file. */
  isSaved: boolean;
  /** Kept out of the list; its messages are not read until it is opened. */
  isArchived: boolean;
  /** When the app archived it by itself. */
  archivedByItself?: number;
  /** When the user brought it back from the archive or from an earlier session. */
  restoredAt?: number;
  /** The user does not want the app to archive it by itself. */
  keptFromArchive?: boolean;
  /** The title of the chat that it was branched from. */
  branchOf?: string;
  isWorking: boolean;
  /** Where the agent works, when that is not the folder of the project. */
  worktree?: string;
  /** The first message makes a worktree that begins at this branch. */
  worktreeFrom?: string;
  /** After a limit. The agent goes on by itself then, in milliseconds. */
  goesOnAt?: number;
  idleRule?: IdleRule;
  /** When the agent looks at the rule, in milliseconds. Not saved, so that no old chat begins to work after a restart. */
  idleAt?: number;
  /** Of the agent that answered last. It goes on there, also after a restart. */
  session?: AgentSession;
  /** An earlier message that is in the message box again, and what was in the box before. Not saved. */
  editing?: { id: string; before: Draft | null };
  /** How full the memory of the agent is. Not saved, because the agent tells it again. */
  context?: Context;
  /** What its agents left running, and what ended a moment ago. Not saved, because they end with the app. */
  tasks: BackgroundTask[];
  /** Only in the right sidebar, never saved, and gone when it closes, until the user keeps it. */
  side?: Side;
  /** The agent looks for a name. Not saved. */
  isNaming?: boolean;
  /** Its last reply ended while the user looked at something else. Not saved. */
  unseen?: "done" | "failed";
  /** The port with the picture of its browser, while that is open. Not saved. */
  browser?: number;
}

/** What makes a chat a side chat, see `askAside`. */
export interface Side {
  /** The id of the chat that it is about. */
  of: string;
  /** Its own messages begin here. Those before are of that chat, and only the agent sees them. */
  from: number;
  /** That of the other chat. The first message goes to a copy of it. */
  session?: AgentSession;
}

/** Who gets a message in place of the agent of the chat. */
export interface Assignee {
  /** The id of the agent. */
  agent: string;
  /** The session of an earlier subagent, which goes on. */
  session?: string;
  model?: string;
  effort?: string;
}

export interface Context {
  /** The id of the agent it belongs to. */
  agent: string;
  /** In tokens. */
  used: number;
  /** Null until the agent tells it. */
  size: number | null;
}

const SIDE_TITLE = "By the way";
/** The messages before are of the main chat, and an agent would like to go on with them. */
const SIDE_NOTE = `<krakencode_note>
This note is from the app, not from the user. This is a side chat: the user has a question while the main chat goes on without you. What was said before is only for reference, so do not go on with that work. Answer the question, briefly. Read what you need, but change no files and start no subagents, unless the user asks for that here.
</krakencode_note>`;

/** So that going back and forth between chats is instant. */
const KEPT_BEFORE = 2;
/** After a change, so that what leaves the screen is gone first. */
const LET_GO_DELAY = 1000;

/** While an agent writes, the chat is saved this often. */
const SAVE_DELAY = 2000;
/** And rests this many times as long as a save takes. */
const SAVE_REST = 50;
/** And writes no more than this to the disk, on average. A save writes the whole file. */
const BYTES_PER_MS = 2000;
/** Agents that wait for a next message. Each one is a running program. */
const MOST_WAITING = 3;
/** An agent that nobody needed for so long ends. The next message starts it again in the same session. */
const SLEEP_AFTER = 15 * 60_000;
const SLEEP_CHECK = 60_000;

/** Before the files are looked at again, while an agent works. */
const FILES_DELAY = 700;

/** How often it is checked whether a limit is over. One long timer would stand still while the computer sleeps. */
const LIMIT_CHECK = 15_000;
/** After a limit ends, because clocks differ. */
const LIMIT_REST = 30_000;
/** A limit that ended while the app was closed: for so long the user still expects the agent to go on. */
const LIMIT_EXPECTED = 12 * 3_600_000;

/** The chats of each project, in `.kraken/chats`. A reply goes on while another chat is open. */
export const useChatsStore = defineStore("chats", () => {
  const agents = useAgentsStore();
  const drafts = useDraftStore();
  const limits = useLimitsStore();
  const worktrees = useWorktreesStore();
  const own = useOwnChats();
  const { openPath, worktree } = storeToRefs(useProjectStore());

  const all: Map<string, Chat> = reactive(new Map<string, Chat>());
  /** The open chat of each project. */
  const activeIds = shallowReactive(new Map<string, string>());
  /** The chats that the right sidebar shows. The center has another one. */
  const aside = shallowReactive(new Set<string>());
  const error = shallowRef<string | null>(null);

  const active = computed(() => all.get(activeIds.get(openPath.value ?? "") ?? "") ?? null);

  /** Every chat of every project, newest first. One without a message, or only on the side, is not in the list. */
  function allChats(): Chat[] {
    return [...all.values()]
      .filter((chat) => !chat.isArchived && !chat.side && (chat.isSaved || chat.messages.length > 0))
      .sort((a, b) => b.updatedAt - a.updatedAt);
  }

  /** The chats that were put away, newest first. */
  function archivedChats(): Chat[] {
    return [...all.values()].filter((chat) => chat.isArchived).sort((a, b) => b.updatedAt - a.updatedAt);
  }

  function subagentsOf(chat: Chat): Subagent[] {
    return latestTurns(turnsIn(chat));
  }

  function turnsIn(chat: Chat): Subagent[] {
    return chat.isLoaded ? chatSubagents(chat.messages) : chat.savedSubagents;
  }

  /** All that one subagent did, the first work first. `id` is that of any of its turns. */
  function threadOf(chat: Chat, id: string): Subagent[] {
    return turnsOf(turnsIn(chat), id);
  }

  /** Without those that left the list. One that works again is back. */
  function listedSubagents(chat: Chat): Subagent[] {
    const cleared = new Set(chat.cleared);
    return subagentsOf(chat).filter(({ id, status }) => status === "running" || !cleared.has(id));
  }

  /** Takes finished subagents out of the list. Without ids, all of them. */
  function clearSubagents(id: string, subagents?: string[]): void {
    const chat = all.get(id);
    if (!chat) return;
    const finished = () => subagentsOf(chat).flatMap(({ id, status }) => (status === "running" ? [] : [id]));
    // An agent can name an earlier turn, but the last one stands in the list.
    const wanted = subagents?.map((one) => threadOf(chat, one).pop()?.id ?? one) ?? finished();
    chat.cleared = [...new Set([...chat.cleared, ...wanted])];
  }

  function bringBackSubagents(id: string, subagents: string[]): void {
    const chat = all.get(id);
    if (chat) chat.cleared = chat.cleared.filter((known) => !subagents.includes(known));
  }

  /** The open chat shows the list of its subagents. */
  const isManagingSubagents = shallowRef(false);

  /** The subagent whose work the open chat shows. Null shows the chat. */
  const shownSubagent = shallowRef<string | null>(null);

  function showSubagent(chat: Chat, id: string): void {
    open(chat.id);
    shownSubagent.value = id;
  }

  /** The chats that the user looks at now, while the app is in front. The app tells them. */
  const seenIds = shallowRef<string[]>([]);
  /** The chats of the spaces that the right sidebar keeps alive. */
  const asideShown = shallowRef<string[]>([]);
  watch(seenIds, (ids) => {
    for (const id of ids) {
      const chat = all.get(id);
      if (chat) chat.unseen = undefined;
    }
  });

  /** Words that a chat shows as soon as it is open. */
  const wanted = shallowRef<{ chat: string; text?: string; passage?: Mention } | null>(null);

  /** What the agents can do in the app. The app sets it, because it knows the other features. */
  const appTools = shallowRef<(chat: Chat, tool: string, input: Record<string, unknown>) => Promise<string | AppReply>>(
    () => Promise.reject(new Error("The app is not ready.")),
  );

  /** Its browser was closed. */
  function dropBrowser(id: string): void {
    const chat = all.get(id);
    if (chat) chat.browser = undefined;
  }

  const runningTasks = ({ tasks }: Chat): BackgroundTask[] => tasks.filter(({ endedAt }) => endedAt === undefined);

  /** The agent works, or one of its subagents does after the reply. */
  const isActive = ({ isWorking, messages }: Chat): boolean =>
    isWorking || messages.some((message) => hasRunning(message));

  const isWaiting = ({ messages }: Chat): boolean => {
    const last = messages[messages.length - 1];
    return last?.role === "agent" && last.approvals.length > 0;
  };

  /** What the user has to look at, as a number on the icon of the app. */
  const waitingCount = computed(() => {
    const { notifiesOfAnswers, notifiesOfEnds } = useSettingsStore();
    return allChats().filter((chat) => (isWaiting(chat) ? notifiesOfAnswers : notifiesOfEnds && chat.unseen)).length;
  });
  watch(waitingCount, showCount, { immediate: true });

  // Files

  const filesOf = (project: string) => krakenOf(project, "chats");
  const timers = new Map<string, number>();
  /** What the last save of each chat wrote, and how long it took. */
  const saves = new Map<string, LastSave & { took: number }>();

  // One after the other, so that a deleted chat is not written again.
  let last: Promise<unknown> = Promise.resolve();
  /** A save that works takes back only this, and not what went wrong elsewhere. */
  let fileProblem: string | null = null;
  /** Rejects when the work fails. */
  function inTurn(work: () => Promise<void>): Promise<void> {
    const next = last.then(work);
    last = next.catch(() => undefined);
    return next;
  }
  function inOrder(work: () => Promise<void>): Promise<void> {
    return inTurn(work).catch((reason) => report(reason instanceof Error ? reason.message : String(reason)));
  }
  function report(problem: string): void {
    fileProblem = problem;
    error.value = problem;
  }

  /** Chats whose last save is not done, or did not work. They keep their messages. */
  const unsaved = new Map<string, symbol>();

  function save(id: string): Promise<void> {
    window.clearTimeout(timers.get(id));
    timers.delete(id);
    if (all.get(id)?.side) return Promise.resolve();
    const mine = Symbol();
    unsaved.set(id, mine);
    return inOrder(async () => {
      const chat = all.get(id);
      const start = performance.now();
      if (chat?.isLoaded && chat.messages.length > 0) {
        const { inline, problem } = await storeFiles({ project: chat.project, chat: id }, () =>
          all.has(id) ? [...chat.messages, ...chat.queue] : [],
        );
        // Deleted meanwhile, or its messages left the memory.
        if (all.get(id) !== chat || !chat.isLoaded) return;
        // Without the proxies of Vue, which take long to walk through.
        const [messages, queue] = [chat.messages.map((one) => toRaw(one)), chat.queue.map((one) => toRaw(one))];
        const lines = chatLines({ ...chat, archived: chat.isArchived }, messages, queue, inline);
        const written = await saveLines(filesOf(chat.project), id, lines, saves.get(id));
        saves.set(id, { ...written, took: performance.now() - start });
        chat.isSaved = true;
        // Only now does the file hold nothing that it brought from elsewhere.
        own.add(id);
        if (problem) report(problem);
        else if (error.value === fileProblem) error.value = null;
      }
      if (unsaved.get(id) === mine) unsaved.delete(id);
    });
  }

  function saveSoon(id: string): void {
    if (timers.has(id)) return;
    const { took = 0, size = 0 } = saves.get(id) ?? {};
    const pause = Math.max(SAVE_DELAY, took * SAVE_REST, size / BYTES_PER_MS);
    timers.set(
      id,
      window.setTimeout(() => void save(id), pause),
    );
  }
  // Also waits for a save that is going on.
  beforeLeaving(() => Promise.all([...timers.keys()].map(save)).then(() => last));

  const loaded = new Set<string>();

  /** Lists the chats of a project. Reads each project once. */
  async function load(project: string): Promise<void> {
    if (loaded.has(project)) return;
    loaded.add(project);
    try {
      const files = await filesOf(project).list();
      // A chat that is known already came from another project.
      own.adopt(
        project,
        files.flatMap(({ name }) => (all.has(name) ? [] : [name])),
      );
      for (const { name, firstLine } of files) {
        if (all.has(name)) continue;
        const header = own.headerOf(
          name,
          readHeader(firstLine) ?? { title: "Damaged chat", createdAt: 0, updatedAt: 0, subagents: [] },
        );
        const { setup = agents.newSetup(), subagents, archived = false, goesOnAt, ...rest } = header;
        add(project, {
          id: name,
          ...rest,
          goesOnAt: goesOnAt && goesOnAt > Date.now() - LIMIT_EXPECTED ? goesOnAt : undefined,
          setup,
          // None outlives the app.
          savedSubagents: subagents.map((one) => (one.status === "running" ? { ...one, status: "failed" } : one)),
          cleared: subagents.map(({ id }) => id),
          isLoaded: false,
          isSaved: true,
          isArchived: archived,
        });
      }
    } catch (reason) {
      loaded.delete(project);
      error.value = String(reason);
    }
  }

  /** Those that are read now. A second read could bring back an older file later. */
  const loading = new Map<Chat, Promise<void>>();
  /** Those whose file is rewritten outside of the page now. */
  const rewriting = new Map<string, Promise<void>>();

  function loadMessages(chat: Chat): Promise<void> {
    if (chat.isLoaded) return Promise.resolve();
    const known = loading.get(chat);
    if (known) return known;
    const home = { project: chat.project, chat: chat.id };
    // A file that is being rewritten is read after that, so that the old one is never saved back.
    const read = Promise.resolve(rewriting.get(chat.id))
      .catch(() => undefined)
      .then(() => filesOf(chat.project).read(chat.id))
      .then(({ text }) => {
        const { messages, queue } = own.contentOf(chat.id, readMessages(text, home));
        chat.messages = messages;
        chat.queue = queue;
        chat.isLoaded = true;
        // The first save writes the whole file, which also brings an old one up to date.
        saves.delete(chat.id);
      })
      .finally(() => loading.delete(chat));
    loading.set(chat, read);
    return read;
  }

  /** For a change that is saved, which needs all messages, because the file is written as a whole. */
  function whenLoaded(id: string, change: (chat: Chat) => void): void {
    const chat = all.get(id);
    if (!chat) return;
    if (chat.isLoaded) return change(chat);
    loadMessages(chat)
      .then(() => {
        if (all.get(id) === chat) change(chat);
      })
      .catch((reason) => {
        error.value = `Could not change “${chat.title}”: ${reason instanceof Error ? reason.message : String(reason)}`;
      });
  }

  /** Chats with work that waits for something, and goes on with their messages after it. */
  const held = new Map<string, number>();

  async function hold<T>(id: string, work: () => Promise<T>): Promise<T> {
    held.set(id, (held.get(id) ?? 0) + 1);
    try {
      return await work();
    } finally {
      const others = (held.get(id) ?? 1) - 1;
      if (others > 0) held.set(id, others);
      else {
        held.delete(id);
        letGoSoon();
      }
    }
  }

  // The list

  function add(project: string, known: Partial<Chat> = {}): Chat {
    const id = known.id ?? crypto.randomUUID();
    const now = Date.now();
    all.set(id, {
      id,
      project,
      title: "",
      createdAt: now,
      updatedAt: now,
      messages: [],
      queue: [],
      steering: [],
      setup: agents.newSetup(),
      savedSubagents: [],
      cleared: [],
      isLoaded: true,
      isSaved: false,
      isArchived: false,
      isWorking: false,
      tasks: [],
      ...known,
    });
    return all.get(id) as Chat;
  }

  function open(id: string): void {
    const chat = all.get(id);
    if (!chat) return;
    // In the center it is a chat like the others.
    if (chat.side) void keep(id);
    isResuming.value = false;
    aside.delete(id);
    activeIds.set(chat.project, id);
    shownSubagent.value = null;
    isManagingSubagents.value = false;
    error.value = null;
    readSoon(chat);
  }

  function readSoon(chat: Chat): void {
    loadMessages(chat).catch((reason) => {
      error.value = `Could not open “${chat.title}”: ${reason instanceof Error ? reason.message : String(reason)}`;
    });
  }

  /** Shows a chat in the right sidebar. */
  function setAside(id: string): void {
    const chat = all.get(id);
    if (!chat) return;
    aside.add(id);
    if (activeIds.get(chat.project) === id) {
      if (chat.project === openPath.value) create(chat.project);
      // That project gets a new one when it opens.
      else activeIds.delete(chat.project);
    }
    readSoon(chat);
  }

  /** Begins a chat in the right sidebar. */
  function createAside(project: string): string {
    const chat = add(project);
    void placeNew(chat);
    aside.add(chat.id);
    return chat.id;
  }

  /** Lets an empty chat begin where the user wants new ones to work. */
  async function placeNew(chat: Chat): Promise<void> {
    chat.worktreeFrom = undefined;
    placing.delete(chat.id);
    if ((projectPlaces.value[chat.project] ?? chatPlace.value) === "project") return;
    const looking = gitOf(chat.project).head();
    placing.set(chat.id, looking);
    // Outside of Git, or before the first commit, there is only the folder of the project.
    const head = await looking.catch((reason) => console.error("Could not read where a worktree begins.", reason));
    if (placing.get(chat.id) !== looking) return;
    placing.delete(chat.id);
    if (head?.commit) chat.worktreeFrom = head.branch ?? head.commit;
  }
  /** What is asked for those that will begin in a worktree. A first message waits for it. */
  const placing = new Map<string, Promise<unknown>>();
  /** Empty chats whose place the user chose. */
  const placed = new Set<string>();

  const { chatPlace, projectPlaces } = storeToRefs(useSettingsStore());
  watch([chatPlace, projectPlaces], () => {
    for (const chat of all.values()) if (isUnused(chat) && !placed.has(chat.id)) void placeNew(chat);
  });

  const isUnused = (chat: Chat): boolean =>
    chat.isLoaded && !chat.isSaved && !chat.worktree && chat.messages.length === 0;

  /** Opens an empty chat. One that was never used is taken again. `isHere` keeps it in the folder of the project. */
  function create(project: string, isHere = false): void {
    const unused = [...all.values()].find((chat) => chat.project === project && isUnused(chat) && !aside.has(chat.id));
    // An empty chat takes the last choices, also one that waited.
    if (unused) Object.assign(unused, { setup: agents.newSetup(), worktree: undefined, worktreeFrom: undefined });
    const unsent = unused ? undefined : drafts.takeUnsent(project);
    const chat = unused ?? add(project, unsent ? { id: unsent } : {});
    placed.delete(chat.id);
    if (isHere) placing.delete(chat.id);
    else void placeNew(chat);
    open(chat.id);
  }

  /** Opens an empty chat that works in a worktree which is already there. */
  function createIn(project: string, worktree: string): void {
    open(add(project, { worktree }).id);
  }

  /** The open chat is empty, and shows the sessions that the agents already have. */
  const isResuming = shallowRef(false);

  /** Whether a session of an agent belongs to a chat here. */
  function hasSession(project: string, agent: Agent, { id }: PastSession): boolean {
    return [...all.values()].some(
      ({ session, ...chat }) => chat.project === project && session?.id === id && session.agent === agent.id,
    );
  }

  /** Makes a chat of a session that an agent already has. Throws when the agent cannot tell what was said. */
  async function resumeSession(project: string, agent: Agent, past: PastSession): Promise<void> {
    const messages = recalledMessages(await agent.recall(project, past.id), agent.name, past.updatedAt);
    const { id } = add(project, {
      title: past.title,
      createdAt: past.updatedAt,
      updatedAt: past.updatedAt,
      // It is old, but the user wants it now.
      restoredAt: Date.now(),
      messages,
      setup: agents.newSetup(agent.id),
      session: { agent: agent.id, id: past.id },
    });
    open(id);
    await save(id);
  }

  /**
   * Opens a side chat in the right sidebar. Its agent knows all that was said here, and this chat goes on as if nothing
   * was asked. `draft` is the first question, and `begin` what waits in its message box for one.
   */
  function askAside(id: string, draft?: Draft, begin?: UserMessage["content"]): Promise<void> {
    return hold(id, async () => {
      const chat = all.get(id);
      if (!chat) return;
      error.value = null;
      try {
        await loadMessages(chat);
        // Its files are stored first. The side chat reads them there.
        await save(id);
        const { project, setup, worktree, isWorking, session } = chat;
        const text = await writeChat({ title: SIDE_TITLE, createdAt: 0, updatedAt: Date.now() }, chat.messages);
        if (all.get(id) !== chat || chat.project !== project) throw new Error("It was deleted or moved meanwhile.");
        const { messages } = readMessages(text, { project, chat: id });
        // Beside an agent that may do anything, this one asks.
        const mode = agents.modeFor(setup)?.isRisky === false ? setup.mode : null;
        const side = add(project, {
          title: SIDE_TITLE,
          messages,
          cleared: chatSubagents(messages).map(({ id }) => id),
          worktree,
          setup: { ...setup, mode },
          // In the middle of a reply a session is not whole. The messages also have what was written so far.
          side: { of: id, from: messages.length, session: isWorking ? undefined : session },
        });
        if (begin) drafts.append(side.id, begin);
        aside.add(side.id);
        if (draft) post(side, draft);
      } catch (reason) {
        error.value = `Could not open a side chat: ${reason instanceof Error ? reason.message : String(reason)}`;
      }
    });
  }

  /** Makes a side chat one like the others, with all that it knows. */
  async function keep(id: string): Promise<void> {
    const chat = all.get(id);
    if (!chat?.side) return;
    const { of, from } = chat.side;
    const main = all.get(of);
    if (chat.title === SIDE_TITLE) chat.title = chatTitle(chat.messages.slice(from)) || main?.title || SIDE_TITLE;
    chat.branchOf = main?.title;
    chat.side = undefined;
    const borrowed = chat.messages
      .slice(0, from)
      .flatMap((message) => (message.role === "user" ? message.attachments : []))
      .filter(({ stored }) => stored);
    if (borrowed.length > 0)
      await inOrder(async () => {
        await chatFilesOf(main?.project ?? chat.project, of).copy(chat.project, id);
        borrowed.forEach((item) => relocate(item, chat.project, id));
      });
    await save(id);
  }

  /** Its space is closed. What the user did not keep goes. */
  function endAside(id: string): void {
    if (all.get(id)?.side) remove(id);
  }

  /**
   * Goes on in a new chat, up to and with one message, or with all of them. The
   * two chats share nothing after that.
   */
  function branch(id: string, from?: string): Promise<void> {
    return hold(id, () => copy(id, from));
  }

  async function copy(id: string, from?: string): Promise<void> {
    const chat = all.get(id);
    if (!chat) return;
    try {
      await keep(id);
      await loadMessages(chat);
      const end = from ? chat.messages.findIndex((message) => message.id === from) + 1 : chat.messages.length;
      const now = Date.now();
      const { title, project, setup, worktree, cleared } = chat;
      // Its files are stored first, so that they can be copied.
      await save(id);
      // As the file has them, so that no part belongs to both chats.
      const header = { title, createdAt: now, updatedAt: now };
      const copyId = crypto.randomUUID();
      const text = await writeChat(header, chat.messages.slice(0, end));
      const { messages } = readMessages(text, { project, chat: copyId });
      await inTurn(async () => {
        if (all.get(id) !== chat || chat.project !== project) throw new Error("It was deleted or moved meanwhile.");
        if (messages.length > 0) await chatFilesOf(project, id).copy(project, copyId);
      });
      // One without messages gets its name from the first one.
      const known = messages.length > 0 ? { ...header, messages, cleared, branchOf: title } : {};
      const created = add(project, { id: copyId, ...known, worktree, setup: { ...setup } });
      open(created.id);
      await save(created.id);
    } catch (reason) {
      error.value = `Could not branch “${chat.title}”: ${reason instanceof Error ? reason.message : String(reason)}`;
    }
  }

  async function rename(id: string, title: string): Promise<void> {
    const chat = all.get(id);
    if (!chat || chat.title === title) return;
    try {
      await loadMessages(chat); // The file is written as a whole.
      chat.title = title;
      await save(id);
    } catch (reason) {
      error.value = String(reason);
    }
  }

  /** Lets the agent of the chat name it after what it is about now. A reply that runs is not disturbed. */
  async function nameByContent(id: string): Promise<void> {
    const chat = all.get(id);
    if (!chat || chat.isNaming) return;
    const before = chat.title;
    error.value = null;
    chat.isNaming = true;
    try {
      await loadMessages(chat);
      const title = await agentApi.writeTitle(chat.project, chat.setup.agent, gistOf(chat.messages));
      // A name that the user gave meanwhile stays.
      if (chat.title === before) await rename(id, title);
    } catch (reason) {
      error.value = `Could not name “${before}”: ${reason instanceof Error ? reason.message : String(reason)}`;
    } finally {
      chat.isNaming = false;
    }
  }

  /** Changes who answers the next message. A running reply goes on as it began. */
  function setUp(id: string, setup: Setup): void {
    whenLoaded(id, (chat) => changeSetup(chat, setup));
  }

  function changeSetup(chat: Chat, setup: Setup): void {
    const { id } = chat;
    if (chat.setup.agent !== setup.agent) {
      // Another agent has other limits. The one that reached its limit still goes on when it is chosen again.
      const last = chat.messages[chat.messages.length - 1];
      const until = last?.role === "agent" && last.agent === agents.agentOf(setup).name ? last.limitedUntil : undefined;
      chat.goesOnAt = until && useSettingsStore().goesOnAfterLimits ? until + LIMIT_REST : undefined;
    }
    chat.setup = setup;
    // The next message is for this choice, and not for the reply that runs with the last one.
    if (chat.isWorking) closed.add(id);
    if (chat.isSaved) void save(id);
  }

  /** Puts a chat away, or brings it back. An archived chat keeps only its header in memory. */
  async function setArchived(id: string, archived: boolean, byItself = false): Promise<void> {
    const chat = all.get(id);
    if (!chat || chat.isArchived === archived) return;
    // Its file has to name the new folder.
    await making.get(id)?.catch(() => undefined);
    chat.isArchived = archived;
    chat.archivedByItself = archived && byItself ? Date.now() : undefined;
    if (archived) markStopped(chat);
    else chat.restoredAt = Date.now();
    try {
      await saveHeader(chat);
    } catch (reason) {
      error.value = String(reason);
      return;
    }
    if (!archived) return;
    aside.delete(id);
    // Free the messages; they are read again when the chat is opened.
    stop(id);
    disconnect(id);
    // A stopped reply still writes its end, and a save can have failed. Then they go later.
    if (!running.has(id) && !timers.has(id) && !unsaved.has(id)) unload(chat);
    chat.tasks = [];
    if (activeIds.get(chat.project) === id) create(chat.project);
  }

  async function setKeptFromArchive(id: string, isKept: boolean): Promise<void> {
    const chat = all.get(id);
    if (!chat) return;
    chat.keptFromArchive = isKept || undefined;
    await saveHeader(chat).catch((reason) => (error.value = String(reason)));
  }

  /** Saves what the list knows about a chat, without reading its messages into the page. */
  async function saveHeader(chat: Chat): Promise<void> {
    const { id, isArchived: archived, archivedByItself, restoredAt, keptFromArchive } = chat;
    if (chat.isLoaded && chat.messages.length > 0) return save(id);
    if (!chat.isSaved) return;
    const files = filesOf(chat.project);
    // In line with the saves, so that neither writes over the other.
    await inOrder(async () => {
      const text = (await files.read(id)).text;
      const header = readHeader(text.split("\n")[0] ?? null);
      if (!header) return;
      const next = { ...header, archived, archivedByItself, restoredAt, keptFromArchive };
      await files.write(id, replaceHeader(text, next));
    });
  }

  /** Ends the work on a chat and takes it out of the app. Its file stays. */
  function forget(chat: Chat): void {
    stop(chat.id);
    disconnect(chat.id);
    release(chat);
    drafts.remove(chat.id);
    window.clearTimeout(timers.get(chat.id));
    timers.delete(chat.id);
    saves.delete(chat.id);
    all.delete(chat.id);
    aside.delete(chat.id);
  }

  /** The worktree of a chat, when no other chat works in it. */
  function ownWorktree({ id, worktree }: Chat): string | undefined {
    return [...all.values()].some((other) => other.id !== id && other.worktree === worktree) ? undefined : worktree;
  }

  /** While an agent works, its files must stay. The snapshots of an edited message are those of its folder. */
  const canMove = (chat: Chat): boolean => !isActive(chat) && !making.has(chat.id) && !chat.editing;

  /** Goes on in another folder. Without a worktree, that is the one of the project. */
  function moveTo(id: string, worktree?: string): void {
    whenLoaded(id, (chat) => {
      if (!canMove(chat)) return;
      placed.add(id);
      placing.delete(id);
      chat.worktreeFrom = undefined;
      if (chat.worktree !== worktree) settleIn(chat, worktree);
    });
  }

  function settleIn(chat: Chat, worktree: string | undefined): void {
    disconnect(chat.id);
    // The agent keeps its session with the old folder. A new one gets the messages.
    Object.assign(chat, { worktree, session: undefined, context: undefined });
    if (chat.isSaved) void save(chat.id);
  }

  /** Goes on in a new worktree. It begins at the commit that is open here, so that the changes fit when they come along. */
  async function moveToNew(id: string, commit: string, withChanges: boolean): Promise<void> {
    const chat = all.get(id);
    if (!chat || !canMove(chat)) return;
    error.value = null;
    try {
      await loadMessages(chat);
      // Nothing may begin in the old folder meanwhile. When it fails, the session goes on there.
      disconnect(id);
      await makeWorktree(chat, commit, withChanges);
    } catch (reason) {
      error.value = `The chat stays where it is, because the worktree was not made. ${String(reason)}`;
    }
  }

  /**
   * Goes on in another project, with its file. A worktree stays, because it belongs to the old one. Rejects when
   * that fails, and then nothing has changed.
   */
  async function moveToProject(id: string, project: string): Promise<void> {
    const chat = all.get(id);
    if (!chat || chat.project === project) return;
    if (!canMove(chat) || runningTasks(chat).length > 0) throw new Error("Its agent still works.");
    const from = chat.project;
    disconnect(id);
    await save(id);
    const moved = inTurn(async () => {
      // Before the old ones go.
      await chatFilesOf(from, id).copy(project, id);
      try {
        if (chat.isSaved) {
          const { text } = await filesOf(from).read(id);
          const header = readHeader(text.split("\n")[0] ?? null);
          if (!header) throw new Error("The file of this chat is damaged.");
          // The agent keeps its session with the old folder. A new one gets the messages.
          const next = replaceHeader(text, { ...header, session: undefined, worktree: undefined });
          await filesOf(project).write(id, next);
          await filesOf(from).trash(id);
        }
      } catch (reason) {
        if ((await filesOf(from).list()).some(({ name }) => name === id)) {
          // It must not be in both. There can be nothing to take back.
          await filesOf(project)
            .trash(id)
            .catch((also) => console.error("Could not take back the moved chat.", also));
          throw reason;
        }
        // The chat is gone from the old project, so it has moved. Only its old files are left.
        report(String(reason));
      }
      // It is another file now.
      saves.delete(id);
      Object.assign(chat, {
        project,
        worktree: undefined,
        worktreeFrom: undefined,
        session: undefined,
        context: undefined,
      });
      const draft = drafts.draftOf(id).attachments;
      for (const message of [...chat.messages, ...chat.queue]) {
        if (message.role === "user") message.attachments.forEach((item) => relocate(item, project, id));
      }
      draft.value.forEach((item) => relocate(item, project, id));
      // So that the draft is kept with the new place.
      draft.value = [...draft.value];
    });
    // A message that is sent meanwhile waits for it.
    making.set(id, moved);
    try {
      await moved;
    } finally {
      making.delete(id);
    }
    aside.delete(id);
    if (activeIds.get(from) === id) create(from);
  }

  /** Other chats whose agent works in the folder of this one now. */
  const neighborsOf = (chat: Chat): Chat[] =>
    chatsAt(chat.worktree ?? chat.project).filter((other) => other.id !== chat.id && !other.side && isActive(other));

  /** One that still waits for its worktree works nowhere yet. */
  const chatsAt = (folder: string): Chat[] =>
    [...all.values()].filter((chat) => (chat.worktree ?? chat.project) === folder && !making.has(chat.id));

  /** The chats that work in a folder, also those that were put away. */
  const chatsIn = (worktree: string): Chat[] => [...all.values()].filter((chat) => chat.worktree === worktree);

  /** Whether an agent works in a folder now. */
  const isBusy = (folder: string): boolean => chatsAt(folder).some(isActive);

  function remove(id: string): void {
    const chat = all.get(id);
    if (!chat) return;
    const { project, title, side } = chat;
    const worktree = ownWorktree(chat);
    forget(chat);
    if (activeIds.get(project) === id) create(project);
    // After a save that is still going on, which may create the file.
    void inOrder(async () => {
      const files = filesOf(project);
      // A chat that was deleted during its first save has files and no chat file. Those of a side chat are of the other one.
      const hasStored = [...chat.messages, ...chat.queue].some(
        (message) => message.role === "user" && message.attachments.some(({ stored }) => stored),
      );
      if (!side && (hasStored || (await files.list()).some(({ name }) => name === id))) await files.trash(id);
      own.remove(id);
      if (!worktree) return;
      await gitOf(project)
        .removeWorktree(worktree)
        .catch((reason) => {
          throw new Error(
            `The worktree of “${title}” is still there. Open “Worktrees” in the menu of the project to look at it. ${reason}`,
          );
        });
    });
  }

  /** For a project that leaves the list. */
  async function closeAll(project: string): Promise<void> {
    const chats = [...all.values()].filter((chat) => chat.project === project);
    chats.forEach(markStopped);
    chats.forEach(({ id }) => stop(id));
    await Promise.all(chats.map(({ id }) => save(id)));
    chats.forEach(forget);
    activeIds.delete(project);
    loaded.delete(project);
    own.leave(project);
  }

  // Replies

  const running = new Map<string, AbortController>();
  /** Chats whose reply was stopped to send the next message at once. */
  const hurried = new Set<string>();
  /** Chats whose reply only waits for its subagents, which do not end with it. */
  const resting = new Set<string>();
  /** Chats whose reply takes no more messages, so they wait for its end. */
  const closed = new Set<string>();
  /** The message of each chat that the user wants back from its agent, and what happens with it then. */
  const wantedBack = new Map<string, { waiting: string; use: () => void }>();
  /** Keeps the messages in order, because a large file takes a moment to read. */
  let steering: Promise<unknown> = Promise.resolve();
  /** Who answers in each chat, the last used at the end. */
  const connections = new Map<string, { agent: string; connection: Connection }>();

  function connect(chat: Chat): Connection {
    const agent = agents.agentOf(chat.setup);
    let current = connections.get(chat.id);
    if (current?.agent !== agent.id) {
      disconnect(chat.id);
      const [session, isCopy] = chat.session ? [chat.session, false] : [chat.side?.session, true];
      current = {
        agent: agent.id,
        connection: agent.connect(
          chat.project,
          listenerOf(chat, agent),
          chat.worktree,
          session?.agent === agent.id ? session.id : undefined,
          isCopy,
        ),
      };
    }
    connections.delete(chat.id);
    connections.set(chat.id, current);
    return current.connection;
  }

  function listenerOf(chat: Chat, agent: Agent): Listener {
    return {
      retired: () =>
        // A side chat must not go on with those of its chat, which may do so at the same time.
        chatSubagents(chat.messages.slice(chat.side?.from ?? 0)).flatMap(
          ({ id, provider, session, task, status, model, effort }) =>
            provider && session && status !== "running"
              ? [{ id, agent: provider, session, title: task, model, effort, failed: status === "failed" }]
              : [],
        ),
      tasks: (source, tasks) => {
        // An archived chat has no list any more.
        if (chat.isLoaded) chat.tasks = [...chat.tasks.filter((task) => task.source !== source), ...tasks];
      },
      browser: (port) => (chat.browser = port),
      useApp: (tool, input) => appTools.value(chat, tool, input),
      // A reply that still ends looks for it by itself.
      woke: () => {
        if (!running.has(chat.id)) void goOn(chat, agent);
      },
      later: (event) => {
        note(chat, agent, event);
        if (event.type !== "subagentEnd") return;
        dropTasks(chat);
        // The agent has not heard yet of one that the user gave work to, so it leaves with the next reply.
        const ended = subagentsOf(chat).find(({ id }) => id === event.id);
        if (!chat.isWorking && !ended?.isAssigned) clearSubagents(chat.id, [event.id]);
      },
      gone: () => {
        for (const message of chat.messages) {
          if (message.role !== "agent" || !(hasRunning(message) || message.approvals.length > 0)) continue;
          closeReply(message, Date.now());
          saveSoon(chat.id);
        }
        dropTasks(chat);
      },
      problem: (message) => (error.value = message),
    };
  }

  function lastReply({ messages }: Chat, isWanted: (message: AgentMessage) => boolean = () => true) {
    for (let i = messages.length - 1; i >= 0; i--) {
      const message = messages[i];
      if (message?.role === "agent" && isWanted(message)) return message;
    }
  }

  /** Adds an event to the last reply, or to the earlier one whose subagent it is about. */
  function note(chat: Chat, { name }: Agent, event: AgentEvent): void {
    const id = "id" in event ? event.id : null;
    const isOwner = event.type.startsWith("subagent")
      ? hasRunning
      : event.type.startsWith("tool")
        ? hasRunningTool
        : null;
    const owner = (id && isOwner && lastReply(chat, (message) => isOwner(message, id))) || lastReply(chat);
    if (!owner) return;
    applyEvent(owner, event, Date.now());
    saveSoon(chat.id);
    if (event.type === "approval") void notify("answer", `${event.agent ?? name} needs your answer`, chat);
  }

  /** Those of a subagent from another agent end with it. */
  function dropTasks(chat: Chat): void {
    const ended = chatSubagents(chat.messages).filter(({ provider, status }) => provider && status !== "running");
    const ids = new Set(ended.map(({ id }) => id));
    chat.tasks = chat.tasks.filter(({ subagent }) => !subagent || !ids.has(subagent));
  }

  function disconnect(id: string): void {
    const current = connections.get(id);
    current?.connection.close();
    const chat = all.get(id);
    // It closes with the agent.
    if (current && chat) chat.browser = undefined;
    connections.delete(id);
    quietSince.delete(id);
  }

  /** A chat whose agent was closed goes on with a new one, which gets the messages. Its subagents and background tasks would end. */
  function closeOldest(): void {
    const isIdle = (id: string) => {
      const chat = all.get(id);
      return !running.has(id) && (!chat || (!isActive(chat) && runningTasks(chat).length === 0));
    };
    const waiting = [...connections.keys()].filter(isIdle);
    waiting.slice(0, Math.max(0, waiting.length - MOST_WAITING)).forEach(disconnect);
    letGoSoon();
  }

  /** Since when nobody needs the agent of a chat, in milliseconds. */
  const quietSince = new Map<string, number>();

  /** Nothing is lost when its program ends: its session has all, and nothing of it still has to be told. */
  function canSleep(chat: Chat, agent: string): boolean {
    return (
      chat.session?.agent === agent &&
      // What it did not hear about after a stop or a failure, it hears only from this program.
      lastReply(chat)?.status === "done" &&
      !running.has(chat.id) &&
      !isActive(chat) &&
      !isWaiting(chat) &&
      runningTasks(chat).length === 0 &&
      !connections.get(chat.id)?.connection.isAwake() &&
      // It hears their results with its next message.
      !listedSubagents(chat).some(({ isAssigned }) => isAssigned) &&
      chat.queue.length === 0 &&
      chat.steering.length === 0 &&
      !chat.browser &&
      !chat.idleAt &&
      !making.has(chat.id) &&
      !placing.has(chat.id) &&
      !held.has(chat.id)
    );
  }

  /** The chat that a running program works for, and whether the user can end it without losing anything. */
  function chatOfSession(session: number): { chat: Chat; canSleep: boolean } | null {
    for (const [id, { agent, connection }] of connections) {
      const chat = all.get(id);
      if (chat && connection.session() === session) return { chat, canSleep: canSleep(chat, agent) };
    }
    return null;
  }

  /** The user does not want to wait until it sleeps by itself. */
  function sleepNow(id: string): void {
    const chat = all.get(id);
    const agent = connections.get(id)?.agent;
    if (!chat || !agent || !canSleep(chat, agent)) return;
    disconnect(id);
    letGoSoon();
  }

  window.setInterval(() => {
    const shown = new Set([active.value?.id, ...asideShown.value, ...seenIds.value]);
    for (const [id, { agent }] of [...connections]) {
      const chat = all.get(id);
      if (!chat || shown.has(id) || !canSleep(chat, agent)) quietSince.delete(id);
      else if (!quietSince.has(id)) quietSince.set(id, Date.now());
      else if (Date.now() - (quietSince.get(id) ?? 0) >= SLEEP_AFTER) disconnect(id);
    }
    letGoSoon();
  }, SLEEP_CHECK);

  /** An agent can work without it, so a failure only takes the undo away. */
  async function remember(place: string): Promise<ChangedFiles | undefined> {
    try {
      const before = await gitOf(place).snapshot();
      return before ? { place, before, paths: [] } : undefined;
    } catch (reason) {
      console.error("Could not remember the files before the reply.", reason);
    }
  }

  /** Nothing for a reply that changed no files. */
  async function compare({ place, before }: ChangedFiles, until?: string): Promise<ChangedFiles | undefined> {
    try {
      const after = until ?? (await gitOf(place).snapshot());
      if (!after || after === before) return;
      const changes = (await gitOf(place).changes({ type: "reply", before, after })) ?? [];
      if (changes.length === 0) return;
      const renamed = changes.flatMap(({ from }) => from ?? []);
      return { place, before, after, paths: changes.map(({ path }) => path), renamed, ...sumOf(changes) };
    } catch (reason) {
      console.error("Could not tell which files the reply changed.", reason);
    }
  }

  /** The agents that may work for the one of the chat. */
  function othersOf({ setup }: Chat): string[] {
    const own = agents.agentOf(setup).id;
    return agents.kept.map(({ id }) => id).filter((id) => id !== own);
  }

  const making = shallowReactive(new Map<string, Promise<void>>());
  /**
   * Goes on after a stop. The next message waits for the same one, so that no second one is made. `withChanges` takes
   * along what is not committed.
   */
  function makeWorktree(chat: Chat, from: string, withChanges = false): Promise<void> {
    const known = making.get(chat.id);
    if (known) return known;
    const made = worktrees
      .make(chat.project, chat.title, from, chat.worktree ?? chat.project, withChanges)
      .then((path) => {
        chat.worktreeFrom = undefined;
        // Deleted meanwhile.
        if (!all.has(chat.id)) return worktrees.discard(chat.project, path);
        settleIn(chat, path);
        // The first save can still go on.
        void save(chat.id);
      })
      .finally(() => making.delete(chat.id));
    making.set(chat.id, made);
    return made;
  }

  async function reply(chat: Chat): Promise<void> {
    chat.setup = agents.usable(chat.setup);
    const agent = agents.agentOf(chat.setup);
    const { id: model = null, effort = null } = chat.setup.model ?? {};
    const { mode } = chat.setup;
    const history = [...chat.messages];
    await follow(chat, agent, async (signal) => {
      await placing.get(chat.id)?.catch(() => undefined);
      const from = chat.worktree ? undefined : chat.worktreeFrom;
      // The chat can also be on its way to another folder.
      if (from || making.has(chat.id)) {
        const message = lastReply(chat);
        if (message) message.preparing = "Making the worktree";
        const stopped = new Promise<void>((resolve) => signal.addEventListener("abort", () => resolve()));
        try {
          await Promise.race([making.get(chat.id) ?? makeWorktree(chat, from ?? ""), stopped]);
        } finally {
          if (message) message.preparing = undefined;
        }
      }
      // Stopped before the agent began.
      if (signal.aborted) return [];
      return connect(chat).answer(history, {
        model,
        effort,
        mode,
        isRisky: agents.modeFor(chat.setup)?.isRisky ?? false,
        others: othersOf(chat),
        note: chat.side && !chat.session ? SIDE_NOTE : undefined,
        isAside: chat.side !== undefined,
        signal,
      });
    });
  }

  /** The agent works by itself, because a background task ended. */
  async function goOn(chat: Chat, agent: Agent): Promise<void> {
    await follow(chat, agent, async (signal) => connections.get(chat.id)?.connection.goOn(signal) ?? []);
  }

  function beginReply(chat: Chat, agent: string): AgentMessage {
    const before = lastReply(chat);
    chat.messages.push({
      id: crypto.randomUUID(),
      role: "agent",
      agent,
      parts: [],
      // Those of subagents that still work. Open questions stand at the end of the chat.
      approvals: before?.approvals.splice(0) ?? [],
      status: "working",
      startedAt: Date.now(),
    });
    // Read back, because only the reactive copy updates the view.
    return chat.messages[chat.messages.length - 1] as AgentMessage;
  }

  /** The agent reads them in the order in which it got them. */
  function takeSteered(chat: Chat): UserMessage | undefined {
    const [id, ...others] = chat.steering;
    chat.steering = others;
    const read = chat.queue.find((message) => message.id === id);
    chat.queue = chat.queue.filter((message) => message !== read);
    return read;
  }

  /** Writes a reply into the chat until it ends. */
  async function follow(
    chat: Chat,
    agentInCharge: Agent,
    begin: (signal: AbortSignal) => Promise<AsyncIterable<AgentEvent> | AgentEvent[]>,
  ): Promise<void> {
    const { id: agentId, name: agent } = agentInCharge;
    let message = beginReply(chat, agent);
    /** The part before each message that the agent read on the way. Its tools can still run. */
    const earlier: AgentMessage[] = [];

    let isLooking = false;
    let hasToLook = false;
    /** Shows what the agent wrote so far, whatever it wrote it with. */
    async function lookAtFiles(): Promise<void> {
      hasToLook = true;
      if (isLooking) return;
      isLooking = true;
      while (hasToLook) {
        hasToLook = false;
        // Tools often end together.
        await new Promise((resolve) => setTimeout(resolve, FILES_DELAY));
        const part = message;
        const files = part.status === "working" && part.files && (await compare(part.files));
        if (files && part.status === "working") part.files = files;
      }
      isLooking = false;
    }

    const abort = new AbortController();
    chat.goesOnAt = undefined;
    chat.idleAt = undefined;
    running.set(chat.id, abort);
    chat.isWorking = true;
    void save(chat.id);
    try {
      const events = await begin(abort.signal);
      // The agent begins with the first event, so this is how the files were before.
      // Beside a side chat the main agent works in the same folder, and its changes would count here.
      message.files = chat.side ? undefined : await remember(chat.worktree ?? chat.project);
      for await (const event of abort.signal.aborted ? [] : events) {
        if (abort.signal.aborted && !isOfSubagent(event)) break;
        if (event.type === "context") {
          chat.context = { agent: agentId, used: event.used, size: event.size };
          continue;
        }
        if (event.type === "session") {
          chat.session = { agent: agentId, id: event.id };
          // From here on it has more than the copy.
          if (chat.side) chat.side.session = undefined;
          continue;
        }
        if (event.type === "limits") {
          limits.change(agentId, event.windows);
          continue;
        }
        if (event.type === "resting") {
          resting.add(chat.id);
          if (chat.queue.length > 0) hurry(chat.id);
          continue;
        }
        if (event.type === "notSteered") {
          chat.steering = chat.steering.slice(1);
          closed.add(chat.id);
          continue;
        }
        if (event.type === "takenBack") {
          useWanted(chat);
          continue;
        }
        if (event.type === "steered") {
          const read = takeSteered(chat);
          if (!read) continue;
          if (wantedBack.get(chat.id)?.waiting === read.id) {
            wantedBack.delete(chat.id);
            error.value = `${agent} had already read the message.`;
          }
          const part = message;
          if (part.parts.length === 0 && part.approvals.length === 0) {
            // It read several at once, and said nothing between them.
            chat.messages.splice(-1, 1, { ...read, sentAt: Date.now() });
            message = beginReply(chat, agent);
            message.files = part.files;
            message.plan = part.plan;
            continue;
          }
          part.status = "done";
          part.endedAt = Date.now();
          earlier.push(part);
          chat.messages.push({ ...read, sentAt: Date.now() });
          message = beginReply(chat, agent);
          if (part.plan?.some(({ status }) => status !== "done")) {
            // The agent goes on with it here, and may not tell it again.
            message.plan = part.plan;
            part.plan = undefined;
          }
          message.files = await remember(chat.worktree ?? chat.project);
          if (part.files) part.files = await compare(part.files, message.files?.before);
          void save(chat.id);
          continue;
        }
        if (!isOfSubagent(event)) resting.delete(chat.id);
        const { length } = message.parts;
        note(chat, agentInCharge, event);
        // It may take now what it did not when it began, or while it asked something.
        if (message.parts.length !== length) void steerWaiting(chat);
        if ((event.type === "subagentWork" ? event.work : event).type === "toolEnd") void lookAtFiles();
      }
      message.status = "done";
    } catch (reason) {
      message.status = abort.signal.aborted ? "stopped" : "failed";
      if (message.status === "failed") message.error = reason instanceof Error ? reason.message : String(reason);
      // Something else can go wrong while a limit is reached.
      const isLimit = message.status === "failed" && /limit|quota|exhausted/i.test(message.error ?? "");
      // Not every agent tells its limits while it answers.
      if (isLimit && !limits.resetOf(agentInCharge)) await limits.load(agentInCharge, true);
      const reset = isLimit && limits.resetOf(agentInCharge);
      if (reset) {
        message.limitedUntil = reset;
        if (useSettingsStore().goesOnAfterLimits) chat.goesOnAt = reset + LIMIT_REST;
      }
    } finally {
      const wasResting = resting.delete(chat.id);
      if (abort.signal.aborted) message.status = wasResting ? "done" : "stopped";
      message.endedAt = Date.now();
      for (const part of [...earlier, message]) endReply(part, message.endedAt);
      chat.steering = [];
      useWanted(chat);
      closed.delete(chat.id);
      if (message.files) message.files = await compare(message.files);
      if (running.get(chat.id) === abort) running.delete(chat.id);
      chat.isWorking = false;
      // The agent has what they found.
      clearSubagents(chat.id);
      chat.updatedAt = Date.now();
      void save(chat.id);
      closeOldest();
    }
    dropTasks(chat);
    const goesOn = hurried.delete(chat.id) || message.status === "done";
    if (goesOn && all.has(chat.id) && chat.queue.length > 0) sendNext(chat);
    else if (all.has(chat.id) && connections.get(chat.id)?.connection.isAwake()) void goOn(chat, agentInCharge);
    else if (isAutomatic(chat)) {
      // The user heard of the reply before it, and did not ask for this.
      if (message.status === "done") waitForIdle(chat);
    } else if (message.status === "done" || message.status === "failed") {
      if (!seenIds.value.includes(chat.id)) chat.unseen = message.status;
      if (message.status === "done") waitForIdle(chat);
      if (!chat.side)
        void notify("end", `${agent} ${message.status === "done" ? "is done" : "could not finish"}`, chat);
      if (message.status === "done") void summarizeWhenFull(chat);
    }
  }

  /** What the agents call the command that summarizes their memory. */
  const SUMMARIZE = "compact";

  /** The message of the user that the last reply answers. */
  function lastAsked({ messages }: Chat): UserMessage | undefined {
    const asked = messages[messages.length - 2];
    return asked?.role === "user" ? asked : undefined;
  }
  const isAutomatic = (chat: Chat) => lastAsked(chat)?.isAutomatic === true;

  function isFull(chat: Chat): boolean {
    const at = Number(useSettingsStore().summarizesAt);
    const { agent, used, size } = chat.context ?? {};
    // Another agent begins with an empty memory.
    return !!at && !!used && !!size && agent === chat.setup.agent && (used / size) * 100 >= at;
  }

  /** Between two replies, because an agent that does it by itself stops in the middle of its work. */
  async function summarizeWhenFull(chat: Chat): Promise<void> {
    const isReady = () =>
      isFull(chat) &&
      all.get(chat.id) === chat &&
      !chat.side &&
      !chat.isArchived &&
      !chat.editing &&
      !isActive(chat) &&
      !isWaiting(chat) &&
      !running.has(chat.id) &&
      chat.queue.length === 0 &&
      // The agent can be slow to tell how much room it has after one.
      lastAsked(chat)?.command !== SUMMARIZE;
    if (!isReady()) return;
    // Without the list, the agent does it by itself when it has to.
    const commands = await agents.findCommands(agents.agentOf(chat.setup), chat.project).catch(() => []);
    if (!commands.some(({ id }) => id === SUMMARIZE) || !isReady()) return;
    chat.messages.push({
      id: crypto.randomUUID(),
      role: "user",
      command: SUMMARIZE,
      isAutomatic: true,
      content: [],
      attachments: [],
      sentAt: Date.now(),
    });
    void reply(chat);
  }

  function sendNext(chat: Chat): void {
    const next = chat.queue.shift();
    if (!next) return;
    ruled.delete(chat.id);
    chat.messages.push({ ...next, sentAt: Date.now() });
    chat.updatedAt = Date.now();
    void reply(chat);
  }

  function send(id: string, draft: Draft): void {
    whenLoaded(id, (chat) => post(chat, draft));
  }

  function post(chat: Chat, draft: Draft): void {
    const { id } = chat;
    error.value = null;
    ruled.delete(id);
    const message: UserMessage = { id: crypto.randomUUID(), role: "user", ...draft, sentAt: Date.now() };
    if (chat.isWorking) {
      chat.queue.push(message);
      void save(id);
      if (resting.has(id)) hurry(id);
      else void steerWaiting(chat);
      return;
    }
    chat.messages.push(message);
    chat.title ||= chatTitle(chat.messages);
    chat.updatedAt = Date.now();
    void reply(chat);
  }

  /** Other chats whose agent works on files of this folder now. */
  const busyIn = (folder: string, but: string): Chat[] =>
    [...all.values()].filter(
      (chat) =>
        chat.id !== but && isActive(chat) && !making.has(chat.id) && overlaps(chat.worktree ?? chat.project, folder),
    );

  /**
   * What the other chats may have changed in `folder` since then, by their titles. A chat that is not in memory is
   * read and let go again, one after the other, because it can be large.
   */
  async function changesOfOthers(chat: Chat, folder: string, since: number) {
    const own = new Set(chat.messages.map((message) => message.id));
    const unread: string[] = [];
    // A chat that cannot be read counts where it can have worked in the folder. Only a moved one could elsewhere.
    const isNear = (project: string, place = project) => project === chat.project || overlaps(place, folder);
    const saved = new Map<string, { project: string; firstLine: string | null; at: number }>();
    for (const { path, name, isMissing } of useProjectStore().places) {
      if (isMissing) continue;
      try {
        for (const { name, firstLine, version } of await filesOf(path).list()) {
          saved.set(name, { project: path, firstLine, at: savedAt(version) });
        }
      } catch (reason) {
        console.error("Could not list the chats.", reason);
        if (isNear(path)) unread.push(`the chats of “${name}”`);
      }
    }

    const changes = new Map<string, { title: string; paths: Set<string> | null }>();
    for (;;) {
      // Asked again each time, because a chat can get loaded or leave the memory meanwhile.
      const next = [...saved].find(
        ([id, { at }]) => id !== chat.id && at >= since && !changes.has(id) && !all.get(id)?.isLoaded,
      );
      if (!next) break;
      const [id, { project, firstLine, at }] = next;
      const header = readHeader(firstLine);
      const title = header ? header.title : "Damaged chat";
      const worktree = header?.worktree;
      try {
        const { messages, queue } = readMessages((await filesOf(project).read(id)).text, { project, chat: id });
        for (const message of [...messages, ...queue]) {
          if (message.role === "user") message.attachments.forEach(releasePreview);
        }
        changes.set(id, { title, paths: changedSince({ messages, project, worktree }, folder, since, own, at) });
      } catch (reason) {
        console.error("Could not read what a chat changed.", reason);
        changes.set(id, { title, paths: isNear(project, worktree) ? null : new Set() });
      }
    }
    // Those in memory are newer than their files. They come last, so that nothing happens between them and the answer.
    for (const other of all.values()) {
      if (other.id === chat.id || !other.isLoaded) continue;
      const { id, title } = other;
      try {
        const at = saved.get(id)?.at ?? Infinity;
        changes.set(id, { title, paths: changedSince(other, folder, since, own, at) });
      } catch (reason) {
        console.error("Could not read what a chat changed.", reason);
        changes.set(id, { title, paths: isNear(other.project, other.worktree) ? null : new Set() });
      }
    }
    return { changes: [...changes.values()], unread };
  }

  /** What editing the message `from` can undo. Null when the replies from there on changed no files. */
  async function lookAtUndo(id: string, from: string): Promise<Undoable | null> {
    const chat = all.get(id);
    const index = chat?.messages.findIndex((message) => message.id === from) ?? -1;
    if (!chat || index < 0) return null;
    const place = chat.worktree ?? chat.project;
    const replies = chat.messages.slice(index).flatMap((message) => (message.role === "agent" ? [message] : []));
    const spans = replies.flatMap(({ files, startedAt = 0 }) =>
      files?.place === place ? [{ before: files.before, after: files.after, startedAt }] : [],
    );
    if (spans.length === 0) return null;
    const touched = await gitOf(place).touched(spans.map(({ before, after }) => ({ before, after })));
    const since = Math.min(...spans.map(({ startedAt }) => startedAt));

    const { changes, unread } = await changesOfOthers(chat, place, since);
    const by: string[] = [];
    const others = new Set<string>();
    const wanted = new Set(touched.map(({ path }) => wholePath(place, path)));
    for (const { title, paths } of changes) {
      const name = `“${title || "New chat"}”`;
      if (!paths) {
        unread.push(name);
        continue;
      }
      const both = [...paths].filter((path) => wanted.has(path));
      if (both.length === 0) continue;
      by.push(name);
      both.forEach((path) => others.add(path));
    }
    const isShared = (path: string) => unread.length > 0 || others.has(wholePath(place, path));
    return {
      safe: touched.filter(({ path }) => !isShared(path)),
      shared: touched.filter(({ path }) => isShared(path)),
      by,
      unread,
      busy: busyIn(place, id).map(({ title }) => `“${title || "New chat"}”`),
    };
  }

  /**
   * Makes the chosen files as they were, and says whether it did. Looks again first, because other chats went on
   * since the user chose.
   */
  async function undoFiles(chat: Chat, from: string, { files, shared }: Undo): Promise<boolean> {
    const now = await lookAtUndo(chat.id, from);
    // The user cancelled meanwhile, or deleted the chat.
    if (all.get(chat.id) !== chat || chat.editing?.id !== from) return false;
    if (!now) throw new Error("Its files can no longer be undone here.");
    if (now.busy[0]) throw new Error(`${now.busy[0]} is working in this folder. Send again when it is done.`);
    const chosen = new Set(files.map(({ path }) => path));
    if (now.shared.some(({ path }) => chosen.has(path))) {
      throw new Error("Another chat may have changed some of these files meanwhile. Look at the choice again.");
    }
    if (chat.isWorking) throw new Error("Its agent began to work meanwhile. Send again when it is done.");
    // Its own subagents must not write meanwhile. They end with this message anyway.
    disconnect(chat.id);
    try {
      await gitOf(chat.worktree ?? chat.project).putBack([...files, ...shared]);
    } catch (reason) {
      throw new Error(`Its files could not be undone. ${String(reason)}`);
    }
    return true;
  }

  /** Chats whose edited message is on its way. */
  const replacing = new Set<string>();

  /** Sends a message in place of an earlier one. What came after that goes, and the files of `undo` become as before. */
  async function sendInstead(id: string, earlier: string, draft: Draft, undo: Undo): Promise<void> {
    const chat = all.get(id);
    if (!chat || chat.isWorking) return;
    if (replacing.has(id)) throw new Error("The message before is still being sent.");
    replacing.add(id);
    let isUndone = false;
    try {
      if (undo.files.length + undo.shared.length > 0) isUndone = await undoFiles(chat, earlier, undo);
    } finally {
      replacing.delete(id);
    }
    const index = chat.messages.findIndex((message) => message.id === earlier);
    // Once the files are as before, the message goes out, also when the user just stopped editing.
    if (all.get(id) !== chat || (!isUndone && chat.editing?.id !== earlier) || index < 0) return;
    if (chat.isWorking) throw new Error("Its files are undone, but its agent began to work meanwhile. Send again.");
    chat.editing = undefined;
    const removed = chat.messages.splice(index);
    for (const message of removed) {
      if (message.role !== "user") continue;
      message.attachments.filter(({ id }) => !draft.attachments.some((kept) => kept.id === id)).forEach(releasePreview);
    }
    // The agent still knows what went. A new session gets only the messages that stay.
    disconnect(id);
    chat.session = undefined;
    chat.context = undefined;
    send(id, draft);
  }

  /** Sends a waiting message at once. A reply that is not done stops there. */
  function sendNow(id: string, waiting: string): void {
    const chat = all.get(id);
    const message = chat?.queue.find((message) => message.id === waiting);
    if (!chat || !message) return;
    chat.queue = [message, ...chat.queue.filter((other) => other !== message)];
    if (!chat.isWorking) return sendNext(chat);
    hurry(id);
  }

  /** Gives the waiting messages to the agent while it works, one after the other. Those that it does not take wait. */
  async function steerWaiting(chat: Chat): Promise<void> {
    const { id } = chat;
    const next = chat.queue.find((message) => !chat.steering.includes(message.id));
    if (!next || next.command || closed.has(id) || resting.has(id) || !agents.agentOf(chat.setup).canSteer) return;
    // A summary with a command is a turn without an answer, so the message comes after it.
    if (lastAsked(chat)?.command === SUMMARIZE) return;
    const reply = running.get(id);
    const steer = async () => {
      // The reply can have ended meanwhile, and the message went out after it.
      if (running.get(id) !== reply || !chat.queue.includes(next)) return false;
      return (await connections.get(id)?.connection.steer([...chat.messages, next])) ?? false;
    };
    chat.steering = [...chat.steering, next.id];
    const attempt = steering.then(steer).catch((reason) => {
      console.error("Could not send the message into the reply.", reason);
      return false;
    });
    steering = attempt;
    if (await attempt) return steerWaiting(chat);
    chat.steering = chat.steering.filter((other) => other !== next.id);
  }

  function assign(id: string, waiting: string, to: Assignee): void {
    void takeBack(id, waiting, () => {
      const chat = all.get(id);
      if (chat) void give(chat, waiting, to);
    });
  }

  /** Calls `use` when the waiting message is free. One that the agent already has is asked back first. */
  async function takeBack(id: string, waiting: string, use: () => void): Promise<void> {
    const chat = all.get(id);
    if (!chat || wantedBack.has(id)) return;
    if (!chat.steering.includes(waiting)) return use();
    wantedBack.set(id, { waiting, use });
    // Until then it is not known which of them the agent has.
    await steering;
    const index = chat.steering.indexOf(waiting);
    if (index < 0) return useWanted(chat);
    try {
      // When it is too late, the reply tells that it was read.
      await connections.get(id)?.connection.takeBack(chat.steering.length - 1 - index);
    } catch (reason) {
      wantedBack.delete(id);
      error.value = String(reason);
    }
  }

  function useWanted(chat: Chat): void {
    const wanted = wantedBack.get(chat.id);
    if (!wanted) return;
    wantedBack.delete(chat.id);
    chat.steering = chat.steering.filter((id) => id !== wanted.waiting);
    // Not when it was read after all.
    if (chat.queue.some(({ id }) => id === wanted.waiting)) wanted.use();
  }

  /** The message leaves the queue at once, so that the agent of the chat does not get it too. */
  async function give(chat: Chat, waiting: string, to: Assignee): Promise<void> {
    const index = chat.queue.findIndex((message) => message.id === waiting);
    const message = chat.queue[index];
    if (!message) return;
    chat.queue = chat.queue.filter((other) => other !== message);
    try {
      await hold(chat.id, () => hand(chat, message, to));
    } catch (reason) {
      chat.queue = [...chat.queue.slice(0, index), message, ...chat.queue.slice(index)];
      error.value = `The message was not given to a subagent. ${reason instanceof Error ? reason.message : reason}`;
    }
    void save(chat.id);
  }

  /** Gives a message to a subagent that did not wait in the queue. Rejects when that does not work. */
  async function assignDraft(id: string, draft: Draft, to: Assignee): Promise<void> {
    const chat = all.get(id);
    if (!chat) return;
    await hold(id, async () => {
      await loadMessages(chat);
      await hand(chat, { id: crypto.randomUUID(), role: "user", ...draft }, to);
    });
  }

  async function hand(chat: Chat, message: UserMessage, to: Assignee): Promise<void> {
    if (message.command) throw new Error("A command only works for the agent of the chat.");
    // It works where the chat does.
    await making.get(chat.id)?.catch(() => undefined);
    // Not the one of a setup that changed meanwhile, which would end the reply.
    const connection = connections.get(chat.id)?.connection ?? connect(chat);
    await connection.assign([...chat.messages, message], {
      agent: to.agent,
      title: messageText(message).trim() || chatTitle([message]),
      earlier: to.session,
      model: to.model ?? null,
      effort: to.effort ?? null,
      mode: chat.setup.mode,
      isRisky: agents.modeFor(chat.setup)?.isRisky ?? false,
      others: othersOf(chat),
    });
    // The user wrote in this chat, so it is in use.
    chat.updatedAt = Date.now();
    message.attachments.forEach(releasePreview);
    error.value = null;
  }

  /** The unsent words to each subagent, by the id of its first turn. They stay until the app closes. */
  const wordsToSubagents = reactive(new Map<string, string>());

  /**
   * Writes to a subagent, at work or not. One that the agent of the chat runs inside itself can only be reached through
   * it, so that gets the message: then this is false. Rejects when it does not work.
   */
  function writeToSubagent(id: string, subagent: string, text: string): Promise<boolean> {
    return hold(id, () => passToSubagent(id, subagent, text));
  }

  async function passToSubagent(id: string, subagent: string, text: string): Promise<boolean> {
    const chat = all.get(id);
    if (chat) await loadMessages(chat);
    const turns = chat ? threadOf(chat, subagent) : [];
    const last = turns[turns.length - 1];
    if (!chat || !last) throw new Error("This subagent is gone.");
    if (!last.provider) {
      send(id, {
        content: [
          `For your subagent “${last.task}”. Pass it on, or let it go on with this if it does not work now:\n\n${text}`,
        ],
        attachments: [],
      });
      return false;
    }
    const message: UserMessage = { id: crypto.randomUUID(), role: "user", content: [text], attachments: [] };
    const connection = connections.get(id)?.connection;
    if (last.status === "running" && (await connection?.writeToSubagent([message], last.id, text))) return true;
    // It can have told its session, or its end, only now.
    const { provider, session, model, effort } = threadOf(chat, last.id).pop() ?? last;
    if (!provider || !session) throw new Error("It was stopped before it began, so there is nothing to go on with.");
    await hand(chat, message, { agent: provider, session, model, effort });
    return true;
  }

  function hurry(id: string): void {
    hurried.add(id);
    stop(id);
  }

  /** Takes a waiting message out, or puts another one in its place. */
  function replaceWaiting(id: string, waiting: string, draft: Draft | null): void {
    const chat = all.get(id);
    if (!chat) return;
    chat.queue = chat.queue.flatMap((message) =>
      message.id !== waiting ? [message] : draft ? [{ id: crypto.randomUUID(), role: "user" as const, ...draft }] : [],
    );
    void save(id);
  }

  /** Puts a waiting message before the one above it. */
  function moveWaitingUp(id: string, waiting: string): void {
    const chat = all.get(id);
    const index = chat?.queue.findIndex((message) => message.id === waiting) ?? -1;
    if (!chat || index < 1) return;
    const queue = [...chat.queue];
    [queue[index - 1], queue[index]] = [queue[index], queue[index - 1]];
    chat.queue = queue;
    void save(id);
  }

  /** Answers the last message again. */
  function retry(id: string): void {
    const chat = all.get(id);
    if (!chat || chat.isWorking) return;
    while (chat.messages[chat.messages.length - 1]?.role === "agent") {
      const removed = chatSubagents(chat.messages.splice(-1));
      removed.filter(({ status }) => status === "running").forEach((subagent) => void stopSubagent(id, subagent.id));
    }
    if (chat.messages.length > 0) void reply(chat);
  }

  /** Goes on after a failure, or after the app closed during the reply. What the agent already did stays. */
  function goOnAfterFailure(id: string): void {
    const chat = all.get(id);
    const last = chat?.messages[chat.messages.length - 1];
    if (!chat || chat.isWorking || last?.role !== "agent") return;
    if (last.parts.length === 0 && chat.messages[chat.messages.length - 2]?.role === "user") retry(id);
    else send(id, { content: ["Continue where you stopped."], attachments: [] });
  }

  /** The agent asks once more what the last reply ended without an answer to. */
  function askAgain(id: string): void {
    const chat = all.get(id);
    if (!chat || chat.isWorking) return;
    send(id, { content: ["I did not answer what you asked. Ask me again if you still need it."], attachments: [] });
  }

  /** Plans it at the wish of the user, also when the setting is off or an earlier plan was cancelled. */
  function goOnAfterLimit(id: string): Promise<void> {
    return hold(id, () => planAfterLimit(id));
  }

  async function planAfterLimit(id: string): Promise<void> {
    const chat = all.get(id);
    if (!chat || chat.goesOnAt) return;
    try {
      await loadMessages(chat);
    } catch (reason) {
      error.value = `Could not open “${chat.title}”: ${reason instanceof Error ? reason.message : String(reason)}`;
      return;
    }
    const agent = agents.agentOf(chat.setup);
    const last = chat.messages[chat.messages.length - 1];
    if (chat.isWorking || last?.role !== "agent" || last.status !== "failed") {
      error.value = "There is nothing to go on with. This works after a limit ended the last reply.";
      return;
    }
    if (!limits.resetOf(agent)) await limits.load(agent, true);
    // The user can have gone on in the meantime.
    if (chat.isWorking || chat.messages[chat.messages.length - 1] !== last) return;
    const reset = limits.resetOf(agent);
    if (!reset) {
      error.value = limits.known[agent.id]?.limits
        ? `${agent.name} has reached no limit now, so you can continue at once.`
        : `${agent.name} does not tell when its limit starts again.`;
      return;
    }
    error.value = null;
    last.limitedUntil = reset;
    chat.goesOnAt = reset + LIMIT_REST;
    void save(id);
  }

  /** The agent waits for the user after the limit. */
  function stayAfterLimit(id: string): void {
    const chat = all.get(id);
    if (!chat) return;
    chat.goesOnAt = undefined;
    whenLoaded(id, () => void save(id));
  }

  // What is planned after this, the user asked for.
  watch(
    () => useSettingsStore().goesOnAfterLimits,
    (goesOn) => {
      for (const chat of goesOn ? [] : [...all.values()].filter(({ goesOnAt }) => goesOnAt)) {
        chat.goesOnAt = undefined;
        // Only a chat with its messages can be saved.
        loadMessages(chat)
          .then(() => save(chat.id))
          .catch((reason) => (error.value = `“${chat.title}” could not be saved. ${reason}`));
      }
    },
  );

  window.setInterval(() => {
    const due = [...all.values()].filter(({ goesOnAt }) => goesOnAt && goesOnAt <= Date.now());
    for (const chat of due) {
      chat.goesOnAt = undefined;
      if (chat.isArchived) continue;
      loadMessages(chat)
        .then(() => goOnAfterFailure(chat.id))
        .catch((reason) => (error.value = `“${chat.title}” could not go on after the limit. ${reason}`));
    }
  }, LIMIT_CHECK);

  // The idle rule

  /** The chats whose agent has looked at the rule since the last message of the user. Else its answer would ask again. */
  const ruled = new Set<string>();

  function waitForIdle(chat: Chat): void {
    chat.idleAt = chat.idleRule && !ruled.has(chat.id) ? Date.now() + chat.idleRule.minutes * 60_000 : undefined;
  }

  function setIdleRule(id: string, rule: IdleRule | undefined): void {
    whenLoaded(id, (chat) => {
      chat.idleRule = rule;
      ruled.delete(id);
      const last = chat.messages[chat.messages.length - 1];
      if (!chat.isWorking && last?.role === "agent" && last.status === "done") waitForIdle(chat);
      void save(id);
    });
  }

  /** The user does something in the chat, so it is not idle. */
  function stayAwake(id: string): void {
    const chat = all.get(id);
    if (chat?.idleAt) waitForIdle(chat);
  }

  const canRunIdleRule = (chat: Chat): boolean =>
    chat.isLoaded && chat.messages.length > 0 && !isWaiting(chat) && canMove(chat);

  function runIdleRule(id: string): void {
    const chat = all.get(id);
    if (!chat?.idleRule || !canRunIdleRule(chat)) return;
    const { text } = chat.idleRule;
    const ask =
      "This chat is idle. Decide whether the following applies now. If so, do it. If not, only say why, briefly.";
    send(id, { content: [`${ask}\n\n${text}`], attachments: [] });
    ruled.add(id);
  }

  window.setInterval(() => {
    for (const chat of all.values()) {
      if (!chat.idleAt || chat.idleAt > Date.now()) continue;
      if (chat.isArchived) chat.idleAt = undefined;
      // Subagents still work, or the agent waits for an answer.
      else if (!canRunIdleRule(chat)) waitForIdle(chat);
      else runIdleRule(chat.id);
    }
  }, 1000);

  /** Ends the reply. Its subagents go on, as far as the agent lets them. */
  function stop(id: string): void {
    const chat = all.get(id);
    const last = chat && lastReply(chat);
    // The agent takes its questions back when it stops, and then nobody knows that there were any.
    if (last?.status === "working") missAnswers(last);
    running.get(id)?.abort();
  }

  /** Before the last save of a reply that is about to be stopped, so that it does not read as cut off by the app. */
  function markStopped(chat: Chat): void {
    const last = lastReply(chat);
    if (last?.status === "working") last.status = resting.has(chat.id) ? "done" : "stopped";
  }

  async function stopSubagent(id: string, subagent: string): Promise<void> {
    try {
      await connections.get(id)?.connection.stopSubagent(subagent);
      error.value = null;
    } catch (reason) {
      error.value = String(reason);
    }
  }

  function answerApproval(id: string, approval: Approval, choice: Choice): void {
    const messages = all.get(id)?.messages ?? [];
    const message = messages[messages.length - 1];
    if (message?.role !== "agent") return;
    closeApproval(message, approval.id);
    noteAnswer(message, approval, choice);
    approval.answer(choice);
  }

  drafts.followEmpty((id) => {
    const chat = all.get(id);
    return chat?.isLoaded && !chat.isSaved && chat.messages.length === 0 ? chat.project : undefined;
  });

  function release({ messages, queue }: Chat): void {
    for (const message of [...messages, ...queue]) {
      if (message.role === "user") message.attachments.forEach(releasePreview);
    }
  }

  // Memory

  /** The chats that were shown, the last first. */
  let shownLast: string[] = [];
  let lettingGo: number | undefined;

  /** A very large file is saved by its name only, so its content is nowhere else. */
  const hasUnsavable = ({ messages }: Chat): boolean =>
    messages.some(
      (message) => message.role === "user" && message.attachments.some(({ file }) => file && file.size > LARGEST_FILE),
    );

  /** Nothing goes on with it, and all that it has can come back from its file. */
  const canLetGo = (chat: Chat): boolean =>
    chat.isLoaded &&
    chat.isSaved &&
    chat.messages.length > 0 &&
    !hasUnsavable(chat) &&
    !isActive(chat) &&
    !running.has(chat.id) &&
    // Its agent can go on by itself, and that reply would be all that the file has.
    !connections.has(chat.id) &&
    runningTasks(chat).length === 0 &&
    !chat.messages.some((message) => message.role === "agent" && message.approvals.length > 0) &&
    chat.queue.length === 0 &&
    chat.steering.length === 0 &&
    !wantedBack.has(chat.id) &&
    !making.has(chat.id) &&
    !placing.has(chat.id) &&
    !held.has(chat.id) &&
    // The message box can show the thumbnails of the message.
    !chat.editing &&
    !replacing.has(chat.id) &&
    !chat.isNaming &&
    !chat.idleAt &&
    !chat.goesOnAt &&
    !chat.browser &&
    wanted.value?.chat !== chat.id;

  /** Leaves what a chat has after the start of the app. */
  function unload(chat: Chat): void {
    chat.savedSubagents = chatSubagents(chat.messages).map(({ parts: _, ...subagent }) => subagent);
    release(chat);
    chat.messages = [];
    chat.queue = [];
    chat.isLoaded = false;
  }

  /** Gives back the memory of the chats that nobody needs. They are read again when opened. */
  function letGo(): void {
    const shown = new Set([active.value?.id, ...asideShown.value, ...seenIds.value]);
    const before = shownLast.filter((id) => !shown.has(id) && all.has(id)).slice(0, KEPT_BEFORE);
    for (const chat of all.values()) {
      const { id } = chat;
      if (shown.has(id) || before.includes(id) || !canLetGo(chat)) continue;
      if (!timers.has(id) && !unsaved.has(id)) unload(chat);
      // All is checked again after the save. One that failed is not tried in a circle.
      else void (timers.has(id) ? save(id) : last).then(() => unsaved.has(id) || letGoSoon());
    }
  }

  function letGoSoon(): void {
    lettingGo ??= window.setTimeout(() => {
      lettingGo = undefined;
      letGo();
    }, LET_GO_DELAY);
  }

  /** Nothing runs, waits or is planned in it, and it is open nowhere. */
  function isAtRest(id: string): boolean {
    const chat = all.get(id);
    return (
      !!chat &&
      chat.isSaved &&
      !chat.side &&
      !isActive(chat) &&
      !isWaiting(chat) &&
      !running.has(id) &&
      !connections.get(id)?.connection.isAwake() &&
      runningTasks(chat).length === 0 &&
      chat.queue.length === 0 &&
      chat.steering.length === 0 &&
      !chat.goesOnAt &&
      !chat.idleRule &&
      !chat.editing &&
      !chat.isNaming &&
      !chat.browser &&
      !making.has(id) &&
      !placing.has(id) &&
      !held.has(id) &&
      !replacing.has(id) &&
      !wantedBack.has(id) &&
      !loading.has(chat) &&
      !timers.has(id) &&
      !unsaved.has(id) &&
      !aside.has(id) &&
      !seenIds.value.includes(id) &&
      wanted.value?.chat !== id &&
      ![...activeIds.values()].includes(id)
    );
  }

  /** One whose messages are in memory must be able to give them back. */
  function canRewrite(id: string): boolean {
    const chat = all.get(id);
    return !!chat && isAtRest(id) && (!chat.isLoaded || canLetGo(chat));
  }

  /**
   * Lets `work` rewrite the file of a chat, in line with the saves. The chat gives back its messages first, so that
   * nothing old is written over the new file. False when it has to stay as it is now.
   */
  async function rewrite(id: string, work: () => Promise<void>): Promise<boolean> {
    let isDone = false;
    const turn = inTurn(async () => {
      const chat = all.get(id);
      if (!chat || !canRewrite(id)) return;
      if (chat.isLoaded) unload(chat);
      await work();
      // The next save writes the whole file.
      saves.delete(id);
      isDone = true;
    });
    rewriting.set(id, turn);
    try {
      await turn;
    } finally {
      if (rewriting.get(id) === turn) rewriting.delete(id);
    }
    return isDone;
  }

  watch(
    () => [active.value?.id, ...asideShown.value],
    (ids) => {
      shownLast = [...new Set([...ids.filter((id) => id !== undefined), ...shownLast])];
      letGoSoon();
    },
    { immediate: true },
  );

  watch(
    openPath,
    (project) => {
      if (!project) return;
      void load(project);
      if (!active.value) create(project);
    },
    { immediate: true, flush: "sync" },
  );

  // The files, the terminals and the changes that show are those of the open chat.
  watch(
    () => active.value?.worktree,
    (open) => (worktree.value = open ?? null),
    { immediate: true, flush: "sync" },
  );

  return {
    active,
    error,
    has: (id: string) => all.has(id),
    chatOf: (id: string) => all.get(id) ?? null,
    aside,
    setAside,
    createAside,
    readSoon,
    loadMessages,
    hold,
    isAtRest,
    canRewrite,
    rewrite,
    allChats,
    archivedChats,
    setArchived,
    setKeptFromArchive,
    subagentsOf,
    threadOf,
    wordsToSubagents,
    writeToSubagent,
    listedSubagents,
    clearSubagents,
    bringBackSubagents,
    isManagingSubagents,
    runningTasks,
    shownSubagent,
    wanted,
    dropBrowser,
    appTools,
    seenIds,
    asideShown,
    showSubagent,
    isResuming,
    hasSession,
    resumeSession,
    isWaiting,
    isActive,
    setUp,
    load,
    open,
    create,
    createIn,
    branch,
    askAside,
    keep,
    endAside,
    rename,
    nameByContent,
    remove,
    closeAll,
    send,
    sendInstead,
    lookAtUndo,
    busyIn,
    sendNow,
    assign,
    takeBack,
    assignDraft,
    replaceWaiting,
    moveWaitingUp,
    ownWorktree,
    canMove,
    moveTo,
    moveToNew,
    moveToProject,
    isMoving: (id: string) => making.has(id),
    neighborsOf,
    chatsIn,
    isBusy,
    retry,
    goOnAfterFailure,
    askAgain,
    chatOfSession,
    sleepNow,
    goOnAfterLimit,
    stayAfterLimit,
    setIdleRule,
    stayAwake,
    canRunIdleRule,
    runIdleRule,
    stop,
    stopSubagent,
    answerApproval,
  };
});
