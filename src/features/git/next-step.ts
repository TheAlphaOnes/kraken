import type { Head } from "../project/git-api";
import type { Sync } from "./publish-api";

export type ActionId = "commit" | "commitAndPush" | "push" | "pull";

export interface Action {
  id: ActionId;
  label: string;
  /** Why it cannot be done now. Empty when it can. */
  reason: string;
}

export interface State {
  head: Head | null;
  sync: Sync | null;
  /** How many files the user chose for the commit. */
  picked: number;
  hasMessage: boolean;
}

const counted = (count: number, name: string) => `${count} ${name}${count === 1 ? "" : "s"}`;

/** Everything that the user can do with their work, and why not. */
export function actionsFor({ head, sync, picked, hasMessage }: State): Action[] {
  const { remote = null, isPublished = false, ahead = 0, behind = 0 } = sync ?? {};
  const noBranch = head?.branch ? "" : "No branch is open. Make one first";
  const noFiles = picked === 0 ? "Choose the files first" : "";
  const noMessage = hasMessage ? "" : "Write a message first";
  const noServer = remote ? "" : "The repository has no server";
  const isApart = behind > 0 ? (ahead > 0 ? "The server has other new commits" : "Pull what is new first") : "";
  return [
    { id: "commit", label: "Commit", reason: noBranch || noFiles || noMessage },
    { id: "commitAndPush", label: "Commit and push", reason: noBranch || noServer || isApart || noFiles || noMessage },
    {
      id: "push",
      label: !isPublished ? "Publish the branch" : ahead > 0 ? `Push ${counted(ahead, "commit")}` : "Push",
      reason: noBranch || noServer || isApart || (isPublished && ahead === 0 ? "Nothing to push" : ""),
    },
    {
      id: "pull",
      label: behind > 0 ? `Pull ${counted(behind, "commit")}` : "Pull",
      reason:
        noBranch ||
        noServer ||
        (behind === 0 ? "Nothing new on the server" : ahead > 0 ? "Both sides have new commits" : ""),
    },
  ];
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
  const { ahead = 0, behind = 0, remote = null } = state.sync ?? {};
  if (!remote || !state.head?.branch) return null;
  if (behind > 0) return find("pull");
  return ahead > 0 ? find("push") : null;
}
