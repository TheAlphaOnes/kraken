import { readAttachment } from "../attachments";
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
 * `home` leads to the drawings and the skills of the project, which a worktree may not have. `give` copies
 * something to where the agent works, and returns its path there.
 */
export async function toPrompt(
  messages: readonly Message[],
  withHistory: boolean,
  home: string,
  give: (path: string) => Promise<string> = async (path) => path,
): Promise<Omit<Prompt, "model" | "effort" | "mode" | "isRisky" | "drawsFirst">> {
  const last = messages[messages.length - 1];
  if (last?.role !== "user") throw new Error("There is no message to answer.");

  const paths = await Promise.all(
    last.attachments
      .filter(({ path, file, stored }) => path && !file && !stored)
      .map(async ({ path = "", isFolder }) => `Attached ${isFolder ? "folder" : "file"}: ${await give(path)}`),
  );
  const contents = await Promise.all(last.attachments.filter(({ file, stored }) => file || stored).map(readAttachment));
  const texts = contents.flatMap((content) => (content.type === "text" ? [content.text] : []));
  const images = contents.flatMap((content) => (content.type === "image" ? [content] : []));

  const mentions = last.content.filter((piece) => typeof piece !== "string");
  const outputs = mentions.flatMap(({ kind, label, text }) =>
    kind === "terminal" && text ? [`The newest output of the terminal “${label}”:\n\n${text}`] : [],
  );
  const projectSkills = await Promise.all(
    mentions
      .filter(({ kind }) => kind === "projectSkill")
      .map(async ({ id, label }) => {
        const [, folder, file] = /^(.*)\/([^/]+)$/.exec(id) ?? [];
        // Its instructions can name other files beside them.
        const place = folder ? `${home ? await give(home + folder) : folder}/${file}` : home + id;
        return `Use the skill “${label}”. Read its instructions first: ${place}`;
      }),
  );
  const drawings = mentions.filter(({ kind }) => kind === "drawing");
  /** Where each drawing is for the agent. */
  const places = new Map<string, string>();
  if (home) for (const { id } of drawings) places.set(id, await give(home + id));

  const servers = mentions.flatMap(({ kind, id }) =>
    kind === "server" ? [`With “${id}” I mean the MCP server of that name. Use its tools.`] : [],
  );

  const apps = mentions.flatMap(({ kind, text }) => (kind === "app" && text ? [text] : []));

  // A command such as `/compact` would take the earlier messages as its words.
  const history = withHistory && !last.command ? historyText(messages.slice(0, -1), home) : "";
  return {
    text: [history, wordsOf(last, home, places), ...projectSkills, ...servers, ...apps, ...outputs, ...paths, ...texts]
      .filter(Boolean)
      .join("\n\n"),
    command: last.command ?? null,
    skills: mentions.flatMap(({ kind, id }) => (kind === "skill" ? [id] : [])),
    images: images.map(({ mediaType, data }) => ({ mediaType, data })),
  };
}

/** What the user wrote, with the words that it answers. */
function wordsOf(message: UserMessage, home: string, places?: Map<string, string>): string {
  const { replyTo, command } = message;
  const asked = askedText(message, home, places);
  if (!replyTo) return asked;
  const quote = `This answers these words of ${replyTo.agent}:\n${replyTo.text.replace(/^/gm, "> ")}`;
  // What follows a command are its words, so they stay first.
  return (command ? [asked, quote] : [quote, asked]).join("\n\n");
}

function askedText({ content }: UserMessage, home: string, places?: Map<string, string>): string {
  return content
    .map((piece) => {
      if (typeof piece === "string") return piece;
      if (piece.kind === "skill") return `$${piece.id}`;
      if (piece.kind === "drawing") return `@${places?.get(piece.id) ?? home + piece.id}`;
      if (piece.kind === "issue") return `${piece.label} (${piece.id})`;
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
