import type { Head } from "../project/git-api";
import type { Hub, PullRequest } from "./github-api";
import type { Sync } from "./publish-api";

export type ActionId =
  "commit" | "commitAndPush" | "push" | "pull" | "join" | "pullRequest" | "publishRepository" | "setUpGithub";

export interface Action {
  id: ActionId;
  label: string;
  /** Why it cannot be done now. Empty when it can. */
  reason: string;
}

export interface State {
  head: Head | null;
  sync: Sync | null;
  /** Null until GitHub has answered. */
  hub: Hub | null;
  /** How many files the user chose for the commit. */
  picked: number;
  hasMessage: boolean;
  /** The server did not answer, so nobody knows what is new there. */
  isUnreachable: boolean;
}

const counted = (count: number, name: string) => `${count} ${name}${count === 1 ? "" : "s"}`;

/** Everything that the user can do with their work, and why not. */
export function actionsFor({ head, sync, hub, picked, hasMessage, isUnreachable }: State): Action[] {
  const { remote = null, isPublished = false, ahead = 0, behind = 0 } = sync ?? {};
  const noBranch = head?.branch ? "" : "No branch is open. Make one first";
  const noFiles = picked === 0 ? "Choose the files first" : "";
  const noMessage = hasMessage ? "" : "Write a message first";
  const noServer = remote ? "" : "The repository has no server";
  const isApart = behind > 0 ? (ahead > 0 ? "Get the new commits of the server first" : "Pull what is new first") : "";
  const open = openPullRequest(hub);
  const isMain = head?.branch === sync?.defaultBranch;
  const forGithub: Action[] =
    hub?.type === "missing" || hub?.type === "signedOut"
      ? [
          {
            id: "setUpGithub",
            label: hub.type === "missing" ? "Install the GitHub program" : "Sign in to GitHub",
            reason: "",
          },
        ]
      : sync && !remote
        ? [
            {
              id: "publishRepository",
              label: "Publish on GitHub",
              reason: head?.commit ? noBranch : "Make a first commit",
            },
          ]
        : hub?.type === "ready"
          ? [
              {
                id: "pullRequest",
                label: open ? `Show pull request #${open.number}` : "Create a pull request",
                reason: open ? "" : noBranch || (isMain ? "Make a new branch first" : isApart),
              },
            ]
          : [];
  return [
    { id: "commit", label: "Commit", reason: noBranch || noFiles || noMessage },
    { id: "commitAndPush", label: "Commit and push", reason: noBranch || noServer || isApart || noFiles || noMessage },
    {
      id: "push",
      label: !isPublished ? "Publish the branch" : ahead > 0 ? `Push ${counted(ahead, "commit")}` : "Push",
      reason: noBranch || noServer || isApart || (isPublished && ahead === 0 ? "Nothing to push" : ""),
    },
    ahead > 0 && behind > 0
      ? { id: "join", label: `Get ${counted(behind, "new commit")}`, reason: noBranch }
      : {
          id: "pull",
          label: behind > 0 ? `Pull ${counted(behind, "commit")}` : "Pull",
          reason: noBranch || noServer || (behind === 0 && !isUnreachable ? "Nothing new on the server" : ""),
        },
    ...forGithub,
  ];
}

export function openPullRequest(hub: Hub | null): PullRequest | null {
  const found = hub?.type === "ready" ? hub.pullRequest : null;
  return found?.state === "open" ? found : null;
}

/** The one that comes next. Null when there is nothing to do. */
export function nextAction(state: State, pushesCommits: boolean): Action | null {
  const actions = actionsFor(state);
  const find = (id: ActionId) => actions.find((action) => action.id === id) ?? null;
  if (state.picked > 0) {
    // A missing message is only a matter of the user.
    const canPush = !actionsFor({ ...state, hasMessage: true }).find(({ id }) => id === "commitAndPush")?.reason;
    return find(pushesCommits && canPush ? "commitAndPush" : "commit");
  }
  const { ahead = 0, behind = 0, remote = null, isPublished = false } = state.sync ?? {};
  if (!state.head?.branch) return null;
  if (!remote) return find("publishRepository");
  if (behind > 0) return find(ahead > 0 ? "join" : "pull");
  if (ahead > 0) return find("push");
  // One that is merged or closed is finished, and everything of the branch is in it.
  const isNew = isPublished && state.hub?.type === "ready" && !state.hub.pullRequest;
  const create = isNew ? find("pullRequest") : null;
  return create?.reason ? null : create;
}
