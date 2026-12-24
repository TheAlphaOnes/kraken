import type { Said } from "./agents/agent";
import { applyEvent, closeReply, type AgentMessage, type Message } from "./conversation";

/** Makes the messages of a chat from what was said in a session of an agent. */
export function recalledMessages(said: readonly Said[], agent: string, time: number): Message[] {
  const messages: Message[] = [];
  let reply: AgentMessage | null = null;
  for (const next of said) {
    if (next.by === "user") {
      reply = null;
      if (next.text) messages.push({ id: crypto.randomUUID(), role: "user", content: [next.text], attachments: [] });
      continue;
    }
    if (!reply) {
      reply = { id: crypto.randomUUID(), role: "agent", agent, parts: [], approvals: [], status: "done" };
      messages.push(reply);
    }
    applyEvent(reply, next.event, time);
  }
  for (const message of messages) {
    if (message.role === "agent") closeReply(message, time);
  }
  return messages;
}
