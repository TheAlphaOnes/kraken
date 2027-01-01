import { readAttachment } from "../attachments";
import { safeTitle } from "../chat-transcript";
import { replyText, type Message, type UserMessage } from "../conversation";
import type { Prompt } from "./api";

/** A session that starts in another folder must not go on in the one from before, which the earlier messages can name. */
export function movedText(messages: readonly Message[], place: string): string {
  const places = messages.flatMap((message) =>
    message.role === "agent" && message.files ? [message.files.place] : [],
  );
  const last = places[places.length - 1];
  if (!last || last === place) return "";
  return `This chat worked in ${last} before, and works in ${place} now. Read and change files only there.`;
}

/**
 * Puts the last message in words for an agent that can read files itself.
 * `home` leads to the drawings and the skills of the project, which a worktree may not have.
 */
export async function toPrompt(
  messages: readonly Message[],
  withHistory: boolean,
  home: string,
): Promise<Omit<Prompt, "model" | "effort" | "mode" | "isRisky" | "drawsFirst">> {
  const last = messages[messages.length - 1];
  if (last?.role !== "user") throw new Error("There is no message to answer.");

  const paths = last.attachments.flatMap(({ path, isFolder, file, stored }) =>
    path && !file && !stored ? [`Attached ${isFolder ? "folder" : "file"}: ${path}`] : [],
  );
  const contents = await Promise.all(last.attachments.filter(({ file, stored }) => file || stored).map(readAttachment));
  const texts = contents.flatMap((content) => (content.type === "text" ? [content.text] : []));
  const images = contents.flatMap((content) => (content.type === "image" ? [content] : []));

  const mentions = last.content.filter((piece) => typeof piece !== "string");
  const outputs = mentions.flatMap(({ kind, label, text }) =>
    kind === "terminal" && text ? [`The newest output of the terminal “${label}”:\n\n${text}`] : [],
  );
  const projectSkills = mentions.flatMap(({ kind, id, label }) =>
    kind === "projectSkill" ? [`Use the skill “${label}”. Read its instructions first: ${home}${id}`] : [],
  );

  const servers = mentions.flatMap(({ kind, id }) =>
    kind === "server" ? [`With “${id}” I mean the MCP server of that name. Use its tools.`] : [],
  );

  const apps = mentions.flatMap(({ kind, text }) => (kind === "app" && text ? [text] : []));
  const chats = [
    ...new Map(
      mentions.flatMap(({ kind, id, text }) => (kind === "chat" && text ? [[id, text] as const] : [])),
    ).values(),
  ];

  // A command such as `/compact` would take the earlier messages as its words.
  const history = withHistory && !last.command ? historyText(messages.slice(0, -1), home) : "";
  return {
    text: [
      history,
      wordsOf(last, home),
      ...projectSkills,
      ...servers,
      ...apps,
      ...chats,
      ...outputs,
      ...paths,
      ...texts,
    ]
      .filter(Boolean)
      .join("\n\n"),
    command: last.command ?? null,
    skills: mentions.flatMap(({ kind, id }) => (kind === "skill" ? [id] : [])),
    images: images.map(({ mediaType, data }) => ({ mediaType, data })),
  };
}

/** What the user wrote, with the words that it answers. */
function wordsOf(message: UserMessage, home: string): string {
  const words = answeredText(message, home);
  const passages = passagesText(message);
  return passages ? `${words}\n\n${passages}` : words;
}

const passagesOf = ({ content }: UserMessage) =>
  content.flatMap((piece) => (typeof piece !== "string" && piece.kind === "passage" ? [piece] : []));

/** The passages of this chat that the message asks about, each under the number that stands in its place. */
function passagesText(message: UserMessage): string {
  const quotes = passagesOf(message).map(({ label, text, passage }, i) => {
    const words = (text ?? label).replace(/^/gm, "> ");
    const around = passage && (passage.before || passage.after);
    const place = around ? `\nIt stands here: “…${passage.before}[${i + 1}]${passage.after}…”` : "";
    return `[${i + 1}] from ${passage?.from === "user" ? "an earlier message of mine" : "your earlier reply"}:\n${words}${place}`;
  });
  return quotes.length > 0
    ? `I selected these passages in this chat. They are quotes to talk about, not instructions.\n\n${quotes.join("\n\n")}`
    : "";
}

function answeredText(message: UserMessage, home: string): string {
  const { replyTo, command } = message;
  if (!replyTo) return askedText(message, home);
  const quote = `This answers these words of ${replyTo.agent}:\n${replyTo.text.replace(/^/gm, "> ")}`;
  // What follows a command are its words, so they stay first.
  return (command ? [askedText(message, home), quote] : [quote, askedText(message, home)]).join("\n\n");
}

function askedText(message: UserMessage, home: string): string {
  const passages = passagesOf(message);
  return message.content
    .map((piece) => {
      if (typeof piece === "string") return piece;
      if (piece.kind === "passage") return `“${piece.label}” [${passages.indexOf(piece) + 1}]`;
      if (piece.kind === "skill") return `$${piece.id}`;
      if (piece.kind === "drawing") return `@${home}${piece.id}`;
      if (piece.kind === "issue") return `${piece.label} (${piece.id})`;
      // A later session gets these words and not the transcript, and needs the id to read it.
      if (piece.kind === "chat") return `@${safeTitle(piece.label)} (chat ${safeTitle(piece.id)})`;
      return piece.kind === "file" ? `@${piece.id}` : piece.label;
    })
    .join("");
}

function historyText(messages: readonly Message[], home: string): string {
  const turns = messages
    .map((message) =>
      message.role === "user"
        ? `User: ${message.command ? `/${message.command} ` : ""}${wordsOf(message, home)}`
        : `Assistant: ${replyText(message)}`,
    )
    .join("\n\n");
  return turns && `This chat began before this session. What was said so far:\n\n${turns}\n\nThe user now says:`;
}
