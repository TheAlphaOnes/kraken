import { useSettingsStore } from "../../../lib/settings";
import { terminalApi } from "../../terminal/api";
import { isOfSubagent, type AgentEvent } from "../conversation";
import type { Agent, AppReply, BackgroundTask, Connection, Listener } from "./agent";
import { agentApi, type LocalEvent } from "./api";
import { EventQueue } from "./event-queue";
import { movedText, toPrompt } from "./prompt";

/** An agent that does not stop by itself is ended after this time. */
const STOP_TIME = 5000;

/** Those with a `steer` in `protocol.rs`. The others stop before they read another message. */
const STEERABLE = ["claude", "codex", "antigravity"];

/** Those with a `take_back` there. */
const GIVES_BACK = ["claude"];

/** The others go to the listener at once. */
type ReplyEvent = Exclude<LocalEvent, { type: "tasks" | "browser" | "appCall" }>;

/** The others end a reply, or begin one. */
type StepEvent = Exclude<ReplyEvent, { type: "done" | "failed" | "exited" | "woke" }>;

const isWoke = ({ type }: ReplyEvent) => type === "woke";

interface Session {
  id: number;
  events: EventQueue<ReplyEvent>;
}

/** A coding agent that is installed on this machine. Rust runs it. */
export function localAgent(id: string, name: string, command?: string, icon?: string): Agent {
  return {
    id,
    name,
    canSteer: STEERABLE.includes(id.split("@")[0]),
    canTakeBack: GIVES_BACK.includes(id.split("@")[0]),
    command,
    icon,
    listing: (project) => agentApi.listing(project, id),
    signIn: (project, method) => agentApi.signIn(project, id, method),
    offer: (project) => agentApi.offer(project, id),
    pastSessions: (project) => agentApi.pastSessions(project, id),
    recall: (project, session) => agentApi.recall(project, id, session),
    connect: (project, listener, worktree, earlier, isCopy) =>
      connect(project, listener, worktree, id, earlier, isCopy),
  };
}

function connect(
  project: string,
  listener: Listener,
  worktree: string | undefined,
  agent: string,
  earlier: string | null = null,
  isCopy = false,
): Connection {
  let session: Session | null = null;
  let opening: Promise<Session> | null = null;
  /** It was only started for a subagent, and heard nothing of the chat yet. */
  let isBlank = false;
  let isClosed = false;
  let isReading = false;
  const home = worktree ? `${project}/` : "";

  /** A reply and a subagent can both need it at the same moment. */
  function open(others: string[], earlier: string | null): Promise<Session> {
    opening ??= start(others, earlier).finally(() => (opening = null));
    return opening;
  }

  async function start(others: string[], earlier: string | null): Promise<Session> {
    const events: Session["events"] = new EventQueue();
    const key = crypto.randomUUID();
    // Rust can tell something before it answers with the id.
    let id = 0;
    /** Whatever comes from the session, also after it was closed. */
    const hear = (event: LocalEvent) => {
      if (event.type === "browser") return listener.browser(event.port);
      if (event.type === "appCall") {
        const answer = (text: string, failed: boolean, pictures: AppReply["pictures"] = []) =>
          agentApi.appAnswer(id, event.id, text, failed, pictures);
        listener
          .useApp(event.tool, event.arguments)
          .then(
            (reply) =>
              typeof reply === "string" ? answer(reply, false) : answer(reply.text, false, reply.pictures ?? []),
            (reason) => answer(reason instanceof Error ? reason.message : String(reason), true),
          )
          .catch((reason) => console.error("Could not answer a tool of the app.", reason));
        return;
      }
      if (event.type !== "tasks") {
        const isBetween = !isReading && !events.has(isWoke);
        if (isBetween && isOfSubagent(event)) return tellLater(id, event as StepEvent);
        // The next message starts it again, with the same session.
        if (isBetween && event.type === "exited" && session?.id === id) return end();
        events.push(event);
        if (event.type === "woke" && !isReading) listener.woke();
        return;
      }
      const { of } = event;
      const source = `${key}/${of ?? ""}`;
      const tasks = event.tasks.map((task) => ({
        ...task,
        source,
        subagent: of ?? task.subagent,
        stop: () => agentApi.stopTask(id, of, task.id),
        output: () => agentApi.taskOutput(id, of, task.id),
        follow: (...look: Parameters<BackgroundTask["follow"]>) => terminalApi.follow(id, of, task.id, ...look),
      }));
      listener.tasks(source, tasks);
    };
    id = await agentApi.open(
      worktree ?? project,
      agent,
      useSettingsStore().creditsKraken,
      earlier,
      isCopy && earlier !== null,
      others,
      listener.retired(),
      hear,
    );
    session = { id, events };
    // The chat can be closed while the agent starts.
    if (isClosed) end();
    return { id, events };
  }

  function toStep(id: number, event: StepEvent, fail: (reason: unknown) => void): AgentEvent {
    if (event.type !== "approval") return event;
    return { ...event, answer: (choice) => void agentApi.answer(id, event.id, choice).catch(fail) };
  }

  /** For a subagent that works longer than its reply. */
  function tellLater(id: number, event: StepEvent) {
    listener.later(toStep(id, event, (reason) => listener.problem(String(reason))));
  }

  /** The next message goes on with the same session, in a new program. */
  function end() {
    if (!session) return;
    listener.gone();
    session.events.push({ type: "exited", message: "This chat was closed." });
    agentApi.close(session.id).catch((reason) => console.error("Could not close the agent.", reason));
    session = null;
    isBlank = false;
  }

  function close() {
    isClosed = true;
    end();
  }

  async function* answer(...[messages, options]: Parameters<Connection["answer"]>): AsyncGenerator<AgentEvent> {
    if ((session && !isBlank) || earlier === null) return yield* reply(messages, options, null);
    let isThere = false;
    try {
      for await (const event of reply(messages, options, earlier)) {
        isThere ||= event.type === "session";
        yield event;
      }
    } catch (reason) {
      if (isThere || options.signal.aborted || isClosed) throw reason;
      // The agent no longer has it. A new one gets the messages instead.
      console.error("Could not go on with the session of the agent.", reason);
      end();
      yield* reply(messages, options, null);
    }
  }

  async function* reply(
    messages: Parameters<Connection["answer"]>[0],
    { model, effort, mode, isRisky, others, note, isAside, signal }: Parameters<Connection["answer"]>[1],
    resumed: string | null,
  ): AsyncGenerator<AgentEvent> {
    // A new session knows nothing, also after a switch from another agent.
    const isNew = (session === null || isBlank) && resumed === null;
    const written = await toPrompt(messages, isNew, home);
    const moved = isNew && !written.command ? movedText(messages, worktree ?? project) : "";
    const prompt = {
      ...written,
      text: [moved, written.text, written.command ? "" : note].filter(Boolean).join("\n\n"),
      model,
      effort,
      mode,
      isRisky,
      drawsFirst: !isAside && useSettingsStore().drawsArchitectureFirst,
      usesSimulator: !isAside && useSettingsStore().agentsUseSimulator,
    };
    if (signal.aborted) return;
    const { id, events } = session ?? (await open(others, resumed));
    const fail = (reason: unknown) => events.push({ type: "failed", message: String(reason) });
    if (signal.aborted) return;
    isBlank = false;
    yield* read({ id, events }, signal, () => void agentApi.prompt(id, prompt).catch(fail));
  }

  const isAwake = () => session?.events.has(isWoke) ?? false;

  async function steer(messages: Parameters<Connection["steer"]>[0]): Promise<boolean> {
    if (!session || !isReading) return false;
    const { id } = session;
    const prompt = await toPrompt(messages, false, home);
    // The model and the mode of the reply stay.
    return agentApi.steer(id, { ...prompt, model: null, effort: null, mode: null, isRisky: false });
  }

  async function takeBack(later: number): Promise<boolean> {
    return session ? agentApi.takeBack(session.id, later) : false;
  }

  async function assign(...[messages, assignment]: Parameters<Connection["assign"]>): Promise<void> {
    const { agent, title, earlier: known, others, ...setup } = assignment;
    // One that goes on knows its task. A new one gets what was said in the chat.
    const prompt = { ...(await toPrompt(messages, known === undefined, home)), ...setup };
    if (!session && !opening) isBlank = true;
    const { id } = session ?? (await open(others, earlier));
    await agentApi.assign(id, agent, title, known, prompt);
  }

  async function writeToSubagent(...[messages, subagent, shown]: Parameters<Connection["writeToSubagent"]>) {
    if (!session) return false;
    const { id } = session;
    const prompt = await toPrompt(messages, false, home);
    // It keeps its own setup.
    return agentApi.writeToSubagent(id, subagent, shown, {
      ...prompt,
      model: null,
      effort: null,
      mode: null,
      isRisky: false,
    });
  }

  async function stopSubagent(subagent: string) {
    if (session) await agentApi.stopSubagent(session.id, subagent);
  }

  async function* goOn(signal: AbortSignal): AsyncGenerator<AgentEvent> {
    if (session && isAwake()) yield* read(session, signal);
  }

  /** Reads until the end of the reply that `begin` asks for, or of the one that waits. */
  async function* read({ id, events }: Session, signal: AbortSignal, begin?: () => void): AsyncGenerator<AgentEvent> {
    const fail = (reason: unknown) => events.push({ type: "failed", message: String(reason) });
    let giveUp: ReturnType<typeof setTimeout> | undefined;
    const stop = () => {
      agentApi.stop(id).catch(fail);
      giveUp = setTimeout(end, STOP_TIME);
    };
    signal.addEventListener("abort", stop, { once: true });

    let isOver = false;
    /** The agent can go on by itself before it sees the message. Then both are one reply, with two ends. */
    let ends = begin ? 1 : 0;
    /** The next event, or null at the end of the reply. */
    async function next(): Promise<StepEvent | null> {
      const event = await events.next();
      if (event.type === "woke") ends += 1;
      if (event.type === "done" || event.type === "failed") ends -= 1;
      if (event.type === "woke" || (event.type === "done" && ends > 0)) return next();
      if (event.type === "failed" && ends > 0) return { type: "text", text: `\n\n${event.message}\n\n` };
      if (event.type !== "done" && event.type !== "failed" && event.type !== "exited") return event;
      isOver = true;
      if (event.type === "exited" && session?.id === id) end();
      if (event.type === "done") return null;
      throw new Error(event.message);
    }

    isReading = true;
    try {
      begin?.();
      for (let event = await next(); event; event = await next()) {
        if (event.type === "session") [earlier, isCopy] = [event.id, false];
        yield toStep(id, event, fail);
      }
    } finally {
      // What still arrives after a stop must not end up in the next reply. Only its subagents go on.
      while (!isOver) {
        const event = await next().catch(() => null);
        if (event && isOfSubagent(event)) tellLater(id, event);
      }
      for (const event of events.take(isOfSubagent, isWoke)) tellLater(id, event as StepEvent);
      if (session?.id === id && events.has(({ type }) => type === "exited")) end();
      isReading = false;
      clearTimeout(giveUp);
      signal.removeEventListener("abort", stop);
    }
  }

  return {
    answer,
    steer,
    takeBack,
    assign,
    writeToSubagent,
    goOn,
    isAwake,
    session: () => session?.id ?? null,
    stopSubagent,
    close,
  };
}
