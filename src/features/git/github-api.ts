import { invoke } from "@tauri-apps/api/core";
import type { Worktree } from "../project/git-api";

/** Mirrors `src-tauri/src/project/github.rs`. */

export interface Check {
  name: string;
  state: "passed" | "failed" | "running" | "skipped";
  url: string;
}

export interface PullRequest {
  number: number;
  title: string;
  url: string;
  state: "open" | "merged" | "closed";
  isDraft: boolean;
  base: string;
  /** Null when nobody has to look. */
  review: "approved" | "changesRequested" | "needed" | null;
  hasConflicts: boolean;
  /** The rules of the repository do not allow a merge yet. */
  isBlocked: boolean;
  /** GitHub merges it when its rules allow that. */
  mergesItself: boolean;
  /** The last commit that is in it. */
  commit: string;
  /** As GitHub writes it. Null until it is merged. */
  mergedAt: string | null;
  checks: Check[];
}

/** Whether the user can work with GitHub in a folder. */
export type Hub =
  | { type: "elsewhere" }
  /** The commands are for a terminal. */
  | { type: "missing"; command: string | null; url: string }
  | { type: "signedOut"; command: string }
  | { type: "ready"; pullRequest: PullRequest | null };

/** A pull request or an issue in a list. */
export interface Listed {
  number: number;
  title: string;
  author: string;
  url: string;
}

export type ItemKind = "pullRequest" | "issue";
/** `mine` are open ones that have to do with the user. */
export type Which = "mine" | "open" | "closed";

export interface Item extends Listed {
  kind: ItemKind;
  state: "open" | "draft" | "merged" | "closed";
  labels: string[];
  /** Why it waits for the user. Only known for `mine`. */
  why: "review" | "failed" | "conflicts" | "changes" | null;
  /** As GitHub writes it. */
  updatedAt: string;
}

/** What somebody wrote under it. */
export interface Remark {
  author: string;
  body: string;
  verdict: "approved" | "changesRequested" | null;
  writtenAt: string;
}

export interface ItemDetails extends Item {
  body: string;
  /** The oldest first. */
  remarks: Remark[];
  /** Only for a pull request, as are the branch and the counts. */
  pullRequest: PullRequest | null;
  branch: string;
  additions: number;
  deletions: number;
  files: number;
}

/** `waiting` is for somebody who has to allow it. */
export type RunState = "queued" | "waiting" | "running" | "passed" | "failed" | "cancelled" | "skipped";

/** One run of a workflow on GitHub Actions. */
export interface Run {
  id: number;
  number: number;
  /** The commit or the pull request that it is about. */
  title: string;
  workflow: string;
  branch: string;
  commit: string;
  /** What started it, such as `push`. */
  event: string;
  state: RunState;
  /** Counts up each time that it runs again. */
  attempt: number;
  startedAt: string;
  updatedAt: string;
  url: string;
}

/** A job, or a step in it. The times are empty before it starts and before it ends. */
export interface RunPart {
  name: string;
  state: RunState;
  startedAt: string;
  endedAt: string;
}

export interface Job extends RunPart {
  id: number;
  steps: RunPart[];
}

export interface RunDetails extends Run {
  jobs: Job[];
}

/** `failedAgain` runs only the jobs that failed, and those that need them. */
export type RunStep = "again" | "failedAgain" | "cancel";

/** `wait` takes back that GitHub merges it by itself. */
export type PullRequestStep = "ready" | "draft" | "close" | "reopen" | "wait";

export type MergeMethod = "squash" | "merge" | "rebase";

export interface NewPullRequest {
  title: string;
  body: string;
  base: string;
  isDraft: boolean;
}

/** Takes the path of a project or of a worktree. */
export function githubOf(project: string) {
  return {
    /** Its repositories on GitHub, each as `owner/name`. */
    names: () => invoke<string[]>("github_names", { project }),
    look: () => invoke<Hub>("github_look", { project }),
    /** What a new pull request can begin with. Without a base, the main branch. */
    draft: (base?: string) => invoke<{ title: string; body: string; base: string }>("github_draft", { project, base }),
    /** An agent writes the title and the text, with a small model. */
    write: (agent: string, base: string, credits: boolean) =>
      invoke<{ title: string; body: string }>("agent_write_pull_request", { project, agent, base, credits }),
    /** Returns the open one when the branch already has it. */
    create: (branch: string, pullRequest: NewPullRequest) =>
      invoke<PullRequest>("github_create", { project, branch, pullRequest }),
    /** Those that the repository allows, the preferred one first. */
    methods: () => invoke<MergeMethod[]>("github_methods", { project }),
    /** Fails when somebody pushed after `commit`. `later` leaves it to GitHub, when its rules allow it. */
    merge: (number: number, method: MergeMethod, commit: string, later: boolean) =>
      invoke<void>("github_merge", { project, number, method, commit, later }),
    change: (number: number, step: PullRequestStep) => invoke<void>("github_change", { project, number, step }),
    /** The checks that failed, as a message for an agent. */
    failures: () => invoke<string>("github_failures", { project }),
    /** What the reviewers wrote and nobody marked as done, as a message for an agent. */
    comments: () => invoke<string>("github_comments", { project }),
    pullRequests: () => invoke<Listed[]>("github_pull_requests", { project }),
    /** Empty when the repository is not on GitHub. */
    issues: () => invoke<Listed[]>("github_issues", { project }),
    /** Empty when the repository is not on GitHub. */
    items: (kind: ItemKind, which: Which) => invoke<Item[]>("github_items", { project, kind, which }),
    read: (kind: ItemKind, number: number) => invoke<ItemDetails>("github_read", { project, kind, number }),
    /** Of GitHub Actions, the newest first. Empty when the repository is not on GitHub. */
    runs: () => invoke<Run[]>("github_runs", { project }),
    run: (id: number) => invoke<RunDetails>("github_run", { project, id }),
    /** The end of what a job printed, or only of its steps that failed. GitHub has it when the job is done. */
    jobLog: (job: number, onlyFailed: boolean) => invoke<string>("github_job_log", { project, job, onlyFailed }),
    changeRun: (id: number, step: RunStep) => invoke<void>("github_change_run", { project, id, step }),
    /** The jobs that failed, as a message for an agent. */
    runFailures: (id: number) => invoke<string>("github_run_failures", { project, id }),
    /** In the name of the user. */
    comment: (kind: ItemKind, number: number, body: string) =>
      invoke<void>("github_comment", { project, kind, number, body }),
    /** Makes a worktree with the branch of the pull request. */
    checkOut: (number: number) => invoke<Worktree>("github_check_out", { project, number }),
    /** Makes a repository on GitHub and pushes the open branch to it. */
    publish: (name: string, isPrivate: boolean) => invoke<void>("github_publish", { project, name, isPrivate }),
  };
}
