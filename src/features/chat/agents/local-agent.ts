import { useSettingsStore } from "../../../lib/settings";
import { terminalApi } from "../../terminal/api";
import type { AgentEvent } from "../conversation";
import type { Agent, BackgroundTask, Connection, Listener } from "./agent";
import { agentApi, type LocalEvent } from "./api";
import { EventQueue } from "./event-queue";
import { toPrompt } from "./prompt";

/** An agent that does not stop by itself is ended after this time. */
const STOP_TIME = 5000;

/** The others go to the listener at once. */
type ReplyEvent = Exclude<LocalEvent, { type: "tasks" | "browser" }>;

interface Session {
  id: number;
  events: EventQueue<ReplyEvent>;
}

/** A coding agent that is installed on this machine. Rust runs it. */
export function localAgent(id: string, name: string, command?: string, icon?: string): Agent {
  return {
    id,
    name,
    command,
    icon,
    listing: (project) => agentApi.listing(project, id),
    signIn: (project, method) => agentApi.signIn(project, id, method),
    offer: (project) => agentApi.offer(project, id),
    pastSessions: (project) => agentApi.pastSessions(project, id),
    recall: (project, session) => agentApi.recall(project, id, session),
    connect: (project, listener, worktree, earlier) => connect(project, listener, worktree, id, earlier),
  };
}

function connect(
  project: string,
  listener: Listener,
  worktree: string | undefined,
  agent: string,
  earlier: string | null = null,
): Connection {
  let session: Session | null = null;
  let isClosed = false;
  let isReading = false;

  async function open(others: string[], earlier: string | null): Promise<Session> {
    const events: Session["events"] = new EventQueue();
    const key = crypto.randomUUID();
    // Rust can tell something before it answers with the id.
    let id = 0;
    /** Whatever comes from the session, also after it was closed. */
    const hear = (event: LocalEvent) => {
      if (event.type === "browser") return listener.browser(event.port);
      if (event.type !== "tasks") {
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
    id = await agentApi.open(worktree ?? project, agent, useSettingsStore().creditsKraken, earlier, others, hear);
    session = { id, events };
    // The chat can be closed while the agent starts.
    if (isClosed) end();
    return { id, events };
  }

  /** The next message goes on with the same session, in a new program. */
  function end() {
    if (!session) return;
    session.events.push({ type: "exited", message: "This chat was closed." });
    agentApi.close(session.id).catch((reason) => console.error("Could not close the agent.", reason));
    session = null;
  }

  function close() {
    isClosed = true;
    end();
  }

  async function* answer(...[messages, options]: Parameters<Connection["answer"]>): AsyncGenerator<AgentEvent> {
    if (session || earlier === null) return yield* reply(messages, options, null);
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
    { model, effort, mode, isRisky, others, signal }: Parameters<Connection["answer"]>[1],
    resumed: string | null,
  ): AsyncGenerator<AgentEvent> {
    // A new session knows nothing, also after a switch from another agent.
    const isNew = session === null && resumed === null;
    const prompt = {
      ...(await toPrompt(messages, isNew, worktree ? `${project}/` : "")),
      model,
      effort,
      mode,
      isRisky,
    };
    if (signal.aborted) return;
    const { id, events } = session ?? (await open(others, resumed));
    const fail = (reason: unknown) => events.push({ type: "failed", message: String(reason) });
    if (signal.aborted) return;
    yield* read({ id, events }, signal, () => void agentApi.prompt(id, prompt).catch(fail));
  }

  const isAwake = () => session?.events.has(({ type }) => type === "woke") ?? false;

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
    async function next(): Promise<Exclude<ReplyEvent, { type: "done" | "failed" | "exited" | "woke" }> | null> {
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
        if (event.type === "session") earlier = event.id;
        if (event.type !== "approval") yield event;
        else {
          const { id: approval } = event;
          yield {
            ...event,
            answer: (choice) => void agentApi.answer(id, approval, choice).catch(fail),
          };
        }
      }
    } finally {
      // What still arrives after a stop must not end up in the next reply.
      while (!isOver) await next().catch(() => null);
      isReading = false;
      clearTimeout(giveUp);
      signal.removeEventListener("abort", stop);
    }
  }

  return { answer, goOn, isAwake, close };
}
