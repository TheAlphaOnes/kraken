import { defineStore } from "pinia";
import { shallowReactive, shallowRef } from "vue";
import { gitOf, type Worktree } from "../project/git-api";
import { useProjectStore } from "../project/project-store";
import { useTerminalsStore } from "../terminal/terminals-store";

/** The folders that the app makes for chats, and what a new one gets. */
export const useWorktreesStore = defineStore("worktrees", () => {
  const project = useProjectStore();
  const terminals = useTerminalsStore();

  /** The page with the worktrees of the open project is in front. */
  const isOpen = shallowRef(false);

  /** What did not go as expected in a new one, by its path. */
  const notes = shallowReactive(new Map<string, string[]>());

  /** Runs what the user wants in each new one. The agent does not wait for it. */
  function settle(made: Worktree): string {
    if (made.notes.length > 0) notes.set(made.path, made.notes);
    if (made.command)
      terminals.run(made.path, made.command).catch((reason) => {
        notes.set(made.path, [...made.notes, `“${made.command}” did not start. ${String(reason)}`]);
      });
    return made.path;
  }

  /** Returns its path. */
  async function make(place: string, title: string, base: string): Promise<string> {
    return settle(await gitOf(place).addWorktree(title, base));
  }

  /** Makes the folder of a chat again, from its branch. */
  async function restore(place: string, worktree: string): Promise<void> {
    settle(await gitOf(place).restoreWorktree(worktree));
    await project.enterAgain();
  }

  return { isOpen, notes, settle, make, restore };
});
