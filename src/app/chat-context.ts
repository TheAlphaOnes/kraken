import type { Ref } from "vue";
import type { Comment } from "../features/changes/changes-store";
import type { ChatAction } from "../features/chat/composer/commands";
import type { Mention } from "../features/chat/conversation";
import { useGithubStore } from "../features/git/github-store";
import { baseName, useProjectStore } from "../features/project/project-store";
import { serversApi } from "../features/toolbox/servers/api";
import { terminalApi } from "../features/terminal/api";
import { titleOf, useTerminalsStore } from "../features/terminal/terminals-store";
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

/** The MCP servers that the agent has. */
async function findServers(agent: string): Promise<Mention[]> {
  const project = useProjectStore().openPath;
  if (!project) return [];
  const servers = await serversApi.reachable(project, agent).catch((reason) => {
    // The rest can still be named, and the page of the servers tells what is wrong.
    console.error(reason);
    return [];
  });
  return servers.map(({ name, isOwn, needsSignIn }) => ({
    kind: "server",
    id: name,
    label: name,
    note: needsSignIn ? "Needs you to sign in, in the toolbox" : isOwn ? "From the settings of the agent" : "From the toolbox",
  }));
}

export async function findMentions(agent: string): Promise<Mention[]> {
  // Loaded on first use, because the drawing engine is large.
  const { useDrawingsStore } = await import("../features/diagrams/drawings-store");
  const drawings = useDrawingsStore();
  const [servers, files] = await Promise.all([findServers(agent), useProjectStore().listFiles()]);
  return [
    ...servers,
    ...useTerminalsStore().tabs.map((tab) => ({
      kind: "terminal" as const,
      id: String(tab.id),
      label: titleOf(tab),
    })),
    ...drawings.drawings.map((drawing) => ({
      kind: "drawing" as const,
      id: drawings.pathOf(drawing),
      label: drawing.name,
    })),
    ...useGithubStore().issues.map(({ number, title, url }) => ({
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

/** An agent can open a file, but it cannot see a terminal. */
export async function readMention(mention: Mention): Promise<Mention> {
  if (mention.kind !== "terminal") return mention;
  // A terminal that was closed meanwhile has nothing to show.
  const text = await terminalApi.text(Number(mention.id)).catch(() => "It was closed.");
  return { ...mention, text };
}
