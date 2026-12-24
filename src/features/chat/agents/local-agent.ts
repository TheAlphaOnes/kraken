import { useSettingsStore } from "../../../lib/settings";
import type { AgentEvent } from "../conversation";
import type { Agent, Connection } from "./agent";
import { agentApi, type LocalEvent } from "./api";
import { EventQueue } from "./event-queue";
import { toPrompt } from "./prompt";

/** An agent that does not stop by itself is ended after this time. */
const STOP_TIME = 5000;

interface Session {
  id: number;
  events: EventQueue<LocalEvent>;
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
    connect: (project, worktree, earlier) => connect(project, worktree, id, earlier),
  };
}

function connect(
  project: string,
  worktree: string | undefined,
  agent: string,
  earlier: string | null = null,
): Connection {
  let session: Session | null = null;
  let isClosed = false;

  async function open(others: string[], earlier: string | null): Promise<Session> {
    const events = new EventQueue<LocalEvent>();
    const id = await agentApi.open(
      worktree ?? project,
      agent,
      useSettingsStore().creditsKraken,
      earlier,
      others,
      (event) => events.push(event),
    );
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

    let giveUp: ReturnType<typeof setTimeout> | undefined;
    const stop = () => {
      agentApi.stop(id).catch(fail);
      giveUp = setTimeout(end, STOP_TIME);
    };
    signal.addEventListener("abort", stop, { once: true });

    let isOver = false;
    /** The next event, or null at the end of the reply. */
    async function next(): Promise<Exclude<LocalEvent, { type: "done" | "failed" | "exited" }> | null> {
      const event = await events.next();
      if (event.type !== "done" && event.type !== "failed" && event.type !== "exited") return event;
      isOver = true;
      if (event.type === "exited" && session?.id === id) end();
      if (event.type === "done") return null;
      throw new Error(event.message);
    }

    try {
      agentApi.prompt(id, prompt).catch(fail);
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
      clearTimeout(giveUp);
      signal.removeEventListener("abort", stop);
    }
  }

  return { answer, close };
}
