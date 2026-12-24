import { readAttachment } from "../attachments";
import { replyText, type Message, type UserMessage } from "../conversation";
import type { Prompt } from "./api";

/** Puts the last message in words for an agent that can read files itself. */
export async function toPrompt(
  messages: readonly Message[],
  withHistory: boolean,
): Promise<Omit<Prompt, "model" | "effort" | "mode" | "isRisky">> {
  const last = messages[messages.length - 1];
  if (last?.role !== "user") throw new Error("There is no message to answer.");

  const paths = last.attachments.flatMap(({ path, file }) => (path && !file ? [`Attached file: ${path}`] : []));
  const contents = await Promise.all(last.attachments.filter(({ file }) => file).map(readAttachment));
  const texts = contents.flatMap((content) => (content.type === "text" ? [content.text] : []));
  const images = contents.flatMap((content) => (content.type === "image" ? [content] : []));

  const mentions = last.content.filter((piece) => typeof piece !== "string");
  const outputs = mentions.flatMap(({ label, text }) =>
    text ? [`The newest output of the terminal “${label}”:\n\n${text}`] : [],
  );
  const projectSkills = mentions.flatMap(({ kind, id, label }) =>
    kind === "projectSkill" ? [`Use the skill “${label}”. Read its instructions first: ${id}`] : [],
  );

  // A command such as `/compact` would take the earlier messages as its words.
  const history = withHistory && !last.command ? historyText(messages.slice(0, -1)) : "";
  return {
    text: [history, wordsOf(last), ...projectSkills, ...outputs, ...paths, ...texts].filter(Boolean).join("\n\n"),
    command: last.command ?? null,
    skills: mentions.flatMap(({ kind, id }) => (kind === "skill" ? [id] : [])),
    images: images.map(({ mediaType, data }) => ({ mediaType, data })),
  };
}

/** What the user wrote, with the words that it answers. */
function wordsOf(message: UserMessage): string {
  const { replyTo, command } = message;
  if (!replyTo) return askedText(message);
  const quote = `This answers these words of ${replyTo.agent}:\n${replyTo.text.replace(/^/gm, "> ")}`;
  // What follows a command are its words, so they stay first.
  return (command ? [askedText(message), quote] : [quote, askedText(message)]).join("\n\n");
}

function askedText({ content }: UserMessage): string {
  return content
    .map((piece) => {
      if (typeof piece === "string") return piece;
      if (piece.kind === "skill") return `$${piece.id}`;
      return piece.kind === "file" || piece.kind === "drawing" ? `@${piece.id}` : piece.label;
    })
    .join("");
}

function historyText(messages: readonly Message[]): string {
  const turns = messages
    .map((message) =>
      message.role === "user"
        ? `User: ${message.command ? `/${message.command} ` : ""}${wordsOf(message)}`
        : `Assistant: ${replyText(message)}`,
    )
    .join("\n\n");
  return turns && `This chat began before this session. What was said so far:\n\n${turns}\n\nThe user now says:`;
}
