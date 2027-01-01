import { useChatsStore } from "../chat/chats-store";
import { useDraftStore } from "../chat/composer/draft-store";
import type { UserMessage } from "../chat/conversation";
import { useWorktreesStore } from "../chat/worktrees-store";
import { githubOf, type Item } from "../git/github-api";
import { gitOf } from "../project/git-api";
import { useProjectStore } from "../project/project-store";
import type { ProjectItem } from "./items-store";
import type { ProjectRun } from "./runs-store";

/** What a chat about it begins with. `open` leaves the message to the user. */
export type Work = NonNullable<Item["why"]> | "open" | "issue";

export const workOf = ({ kind, why }: Item): Work => (kind === "issue" ? "issue" : (why ?? "open"));

/** What the button for it says. */
export const WORK_LABELS: Record<Work, string> = {
  issue: "Work on it",
  review: "Review it",
  failed: "Fix the checks",
  conflicts: "Resolve the conflicts",
  changes: "Answer the review",
  open: "Open in a chat",
};

/**
 * Makes a chat with the first message in its box. The user reads it, and sends it.
 * A pull request gets a worktree with its branch.
 */
export async function beginChat({ project, number, title, url }: ProjectItem, work: Work): Promise<void> {
  const projects = useProjectStore();
  const chats = useChatsStore();
  const link = { kind: "issue" as const, id: url, label: `#${number} ${title}` };
  let content: UserMessage["content"] = work === "issue" ? ["Work on ", link, "."] : [link, " "];
  let place = project;
  if (work !== "issue") {
    const made = await githubOf(project).checkOut(number);
    // The branch can be open in the project itself, and Git allows no second place.
    if (made.path !== project) place = useWorktreesStore().settle(made);
    if (work === "failed") content = [await githubOf(made.path).failures()];
    else if (work === "changes") content = [await githubOf(made.path).comments()];
    else if (work === "conflicts") content = ["Bring the main branch into ", link, " and resolve the conflicts."];
    else if (work === "review")
      content = ["Review the pull request ", link, ". Tell me what is wrong or risky, and change nothing."];
  }
  await projects.open(project);
  if (projects.openPath !== project) throw new Error(projects.error ?? "This project could not be opened.");
  if (place === project) chats.create(project, place === project && work !== "issue");
  else chats.createIn(project, place);
  if (chats.active) useDraftStore().append(chats.active.id, content);
}

/** Makes a chat with what failed in a run in its box. The user reads it, and sends it. */
export async function beginFix({ project, id, branch }: ProjectRun): Promise<void> {
  const projects = useProjectStore();
  const chats = useChatsStore();
  const [failures, head] = await Promise.all([githubOf(project).runFailures(id), gitOf(project).head()]);
  await projects.open(project);
  if (projects.openPath !== project) throw new Error(projects.error ?? "This project could not be opened.");
  // The branch that failed is open there. Else the chat goes where the user wants new ones.
  chats.create(project, head?.branch === branch);
  if (chats.active) useDraftStore().append(chats.active.id, [failures]);
}

export const problemText = (reason: unknown) => String(reason).replace(/^(Error|GitHub|Git: (error|fatal)): /, "");
