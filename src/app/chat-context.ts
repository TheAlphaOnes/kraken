import type { Ref } from "vue";
import type { Comment } from "../features/changes/changes-store";
import { useAgentsStore } from "../features/chat/agents/agents-store";
import { formatChatTranscript, safeTitle } from "../features/chat/chat-transcript";
import { useChatsStore, type Chat } from "../features/chat/chats-store";
import type { ChatAction } from "../features/chat/composer/commands";
import type { Mention } from "../features/chat/conversation";
import { useGithubStore } from "../features/git/github-store";
import { filesOf } from "../features/project/api";
import { baseName, useProjectStore } from "../features/project/project-store";
import { serversApi } from "../features/toolbox/servers/api";
import { terminalApi } from "../features/terminal/api";
import { titleOf, useTerminalsStore } from "../features/terminal/terminals-store";
import { useWebStore } from "../features/web/web-store";
import { shortAge } from "../lib/age";
import { GITHUB_VIEW, SETTINGS_VIEW, TOOLBOX_VIEW, USAGE_VIEW, VIEWS, type ViewId } from "./views";

/** Connects the chat to the rest of the app, which it does not know. */

export function useChatActions(activeView: Ref<ViewId>): ChatAction[] {
  return [...VIEWS.filter(({ id }) => id !== "agent"), GITHUB_VIEW, TOOLBOX_VIEW, USAGE_VIEW, SETTINGS_VIEW].map(
    ({ id, label, icon }) => ({
      name: label.toLowerCase(),
      description: `Open ${label.toLowerCase()}`,
      icon,
      leaves: true,
      run: () => {
        activeView.value = id;
      },
    }),
  );
}

/** The apps that an agent can use, and what it hears when the user names one. The tools are in `agent-tools.ts`. */
const APPS: { id: string; label: string; note: string; use: () => string }[] = [
  {
    id: "draw",
    label: "Draw",
    note: "Make or change a drawing",
    use: () => "Use the drawings of KrakenCode for this: app_draw makes and changes one, app_read_drawing reads one.",
  },
  {
    id: "notes",
    label: "Scratchpad",
    note: "Read your notes and add to them",
    use: () =>
      "With “Scratchpad” I mean my notes in KrakenCode. app_read_notes reads them, and app_add_notes writes at their end.",
  },
  {
    id: "terminal",
    label: "Terminal",
    note: "Prepare a command for you",
    use: () =>
      "Use a terminal of KrakenCode for this: app_open_terminal writes a command that I run, and app_read_terminal reads what it printed.",
  },
  {
    id: "web",
    label: "Browser",
    note: "Show a page beside the chat",
    use: () => {
      const url = useWebStore().active?.url;
      const open = url ? ` The page that I have open there is ${url}.` : "";
      return `With “Browser” I mean the one in KrakenCode. app_show opens a page of localhost there. To use a page yourself, take the tools of the server “browser” when you have them.${open}`;
    },
  },
  {
    id: "changes",
    label: "Changes",
    note: "What is not committed yet",
    use: () =>
      "With “Changes” I mean what is not committed yet. Read it with git, and show it to me with app_show when that helps.",
  },
  {
    id: "simulator",
    label: "Simulator",
    note: "Open, see and control an iOS simulator or Android emulator",
    use: () =>
      "With “Simulator” I mean the iOS simulators and Android emulators of this Mac in KrakenCode. app_simulator_list lists them, app_simulator_open opens one beside the chat, app_simulator_screenshot shows you its screen, and the other app_simulator_ tools tap, swipe, type, press its buttons, open links and apps, and rotate it.",
  },
];

/** The MCP servers that the agent has. */
async function findServers(agent: string, project: string): Promise<Mention[]> {
  const servers = await serversApi.reachable(project, agent).catch((reason) => {
    // The rest can still be named, and the page of the servers tells what is wrong.
    console.error(reason);
    return [];
  });
  return servers.map(({ name, isOwn, needsSignIn }) => ({
    kind: "server",
    id: name,
    label: name,
    note: needsSignIn
      ? "Needs you to sign in, in the toolbox"
      : isOwn
        ? "From the settings of the agent"
        : "From the toolbox",
  }));
}

/** So that many chats do not push the servers and the files out of the menu before the user types. */
const CHATS_AT_ONCE = 8;

const hasMessages = (chat: Chat) => (chat.isLoaded ? chat.messages.length > 0 : chat.isSaved);

/** Whether a message in `current` can name this chat. */
export function canTag(chat: Chat, current: Chat): boolean {
  const isThere = useProjectStore().places.some(({ path, isMissing }) => path === chat.project && !isMissing);
  return chat.id !== current.id && !chat.side && isThere && hasMessages(chat);
}

export const tagOf = (chat: Chat): Mention => ({
  kind: "chat",
  id: chat.id,
  label: chat.title.replace(/[\r\n\u2028\u2029]+/g, " ").trim() || "New chat",
  agent: chat.setup.agent,
});

/** Other chats that the user can tag with `@`, newest first within each group. */
async function findChatMentions(current: Chat): Promise<Mention[]> {
  const chats = useChatsStore();
  const agents = useAgentsStore();
  const projects = useProjectStore();
  const places = projects.places.filter(({ isMissing }) => !isMissing);
  await Promise.all(places.map(({ path }) => chats.load(path)));

  const projectName = (path: string) => places.find((place) => place.path === path)?.name ?? baseName(path);
  const eligible = (chat: Chat) => canTag(chat, current);

  const now = Date.now();
  const toMention = (chat: Chat, at: number): Mention => {
    const isOther = chat.project !== current.project;
    const note = [
      isOther ? projectName(chat.project) : "",
      chat.isArchived ? "Archived" : "",
      shortAge(chat.updatedAt, now),
      agents.agentOf(chat.setup).name,
    ]
      .filter(Boolean)
      .join(" · ");
    return {
      ...tagOf(chat),
      note,
      onlyWhenMatched: isOther || chat.isArchived || at >= CHATS_AT_ONCE,
    };
  };

  const active = chats.allChats().filter(eligible);
  const archived = chats.archivedChats().filter(eligible);
  return [
    ...active.filter(({ project }) => project === current.project),
    ...archived.filter(({ project }) => project === current.project),
    ...active.filter(({ project }) => project !== current.project),
    ...archived.filter(({ project }) => project !== current.project),
  ].map(toMention);
}

/** A chat beside the center can be of another project or worktree. It gets the files of its own. */
export async function findMentions(agent: string, current: Chat): Promise<Mention[]> {
  // Loaded on first use, because the drawing engine is large.
  const { useDrawingsStore } = await import("../features/diagrams/drawings-store");
  const drawings = useDrawingsStore();
  const projects = useProjectStore();
  const { project, worktree } = current;
  const folder = worktree ?? project;
  const [chatMentions, servers, files] = await Promise.all([
    findChatMentions(current),
    findServers(agent, project),
    folder === projects.folder ? projects.listFiles() : filesOf(folder).all(),
  ]);
  // The drawings and the issues are those of the open project.
  const isOpen = project === projects.openPath;
  return [
    ...APPS.map(({ id, label, note }) => ({ kind: "app" as const, id, label, note })),
    ...chatMentions,
    ...servers,
    ...useTerminalsStore().tabs.map((tab) => ({
      kind: "terminal" as const,
      id: String(tab.id),
      label: titleOf(tab),
    })),
    ...(isOpen ? drawings.drawings : []).map((drawing) => ({
      kind: "drawing" as const,
      id: drawings.pathOf(drawing),
      label: drawing.name,
    })),
    ...(isOpen ? useGithubStore().issues : []).map(({ number, title, url }) => ({
      kind: "issue" as const,
      id: url,
      label: `#${number} ${title}`,
    })),
    ...files.map((path) => ({ kind: "file" as const, id: path, label: baseName(path) })),
  ];
}

/** One line per comment: the file, the line and its code, and what the user says. */
export function commentsAsContent(comments: Comment[]): (string | Mention)[] {
  return comments.flatMap(({ path, line, text }, i) => {
    const place = `${line.kind === "removed" ? "removed line" : "line"} ${line.number}`;
    const code = line.text.trim() && ` (\`${line.text.trim()}\`)`;
    const file: Mention = { kind: "file", id: path, label: baseName(path) };
    return [i > 0 ? "\n" : "", file, ` ${place}${code}: ${text}`].filter(Boolean);
  });
}

/** An agent can open a file, but it cannot see a terminal or another chat, and does not know the apps. */
export async function readMention(mention: Mention, current?: Chat): Promise<Mention> {
  if (mention.kind === "app") return { ...mention, text: APPS.find(({ id }) => id === mention.id)?.use() };
  if (mention.kind === "chat") return readChatMention(mention, current);
  if (mention.kind !== "terminal") return mention;
  // A terminal that was closed meanwhile has nothing to show.
  const text = await terminalApi.text(Number(mention.id)).catch(() => "It was closed.");
  return { ...mention, text };
}

async function readChatMention(mention: Mention, current?: Chat): Promise<Mention> {
  const chats = useChatsStore();
  const agents = useAgentsStore();
  const target = chats.chatOf(mention.id);
  if (!target) throw new Error(`The tagged chat “${safeTitle(mention.label)}” is no longer there.`);
  try {
    return await chats.hold(target.id, async () => {
      await chats.loadMessages(target);
      return {
        ...mention,
        text: formatChatTranscript(target, {
          currentProject: current?.project,
          agentName: agents.agentOf(target.setup).name,
        }),
      };
    });
  } catch (reason) {
    const detail = reason instanceof Error ? reason.message : String(reason);
    throw new Error(`Could not read the tagged chat “${safeTitle(mention.label)}”: ${detail}`);
  }
}
