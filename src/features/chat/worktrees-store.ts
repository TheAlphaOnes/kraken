import { defineStore } from "pinia";
import { shallowReactive, shallowRef } from "vue";
import { useMachinesStore } from "../machines/machines-store";
import { gitOf, type Worktree } from "../project/git-api";
import { useProjectStore } from "../project/project-store";
import { useTerminalsStore } from "../terminal/terminals-store";

/** The folders that the app makes for chats, and what a new one gets. */
export const useWorktreesStore = defineStore("worktrees", () => {
  const project = useProjectStore();
  const terminals = useTerminalsStore();
  const machines = useMachinesStore();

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

  /**
   * Returns its path. `from` is where the chat was. With its changes, the new one gets a copy of what is not committed
   * there. With a machine, it is there as well, and the agent works on that side.
   */
  async function make(
    place: string,
    title: string,
    base: string,
    from: string,
    withChanges: boolean,
    machine?: string,
  ): Promise<string> {
    const made = await gitOf(place).addWorktree(title, base, from);
    if (withChanges) made.notes.push(await copyChanges(from, made.path));
    if (machine) {
      try {
        await machines.place(place, made.path, machine);
      } catch (reason) {
        await discard(place, made.path).catch((left) => console.error("Could not remove the new worktree.", left));
        throw reason;
      }
    }
    return settle(made);
  }

  /** Returns what to tell the user. The worktree is there in any case. */
  async function copyChanges(from: string, to: string): Promise<string> {
    try {
      const before = await gitOf(to).snapshot();
      const after = await gitOf(from).snapshot();
      if (!before || !after || before === after) return "There were no changes to copy.";
      const changes = (await gitOf(to).changes({ type: "reply", before, after })) ?? [];
      const paths = new Set(changes.flatMap(({ path, from }) => (from ? [path, from] : [path])));
      await gitOf(to).putBack([...paths].map((path) => ({ path, tree: after })));
      const count = changes.length === 1 ? "1 file that is" : `${changes.length} files that are`;
      const copied = `Copied ${count} not committed. The folder from before still has them too.`;
      // A snapshot leaves out large files.
      const left = ((await gitOf(from).changes()) ?? []).filter(({ path }) => !paths.has(path));
      if (left.length === 0) return copied;
      return `${copied} Too large to copy: ${left.map(({ path }) => path).join(", ")}.`;
    } catch (reason) {
      return `The files that are not committed were not copied. ${String(reason)}`;
    }
  }

  /** For a new one whose chat is gone. All that it has is also elsewhere. */
  async function discard(place: string, worktree: string): Promise<void> {
    await terminals.closeAll(worktree);
    await gitOf(place).removeWorktree(worktree, true);
  }

  /** Chats where the user does not want to hear that another one works in the same folder. */
  const hushed = shallowReactive(new Set<string>());

  /** Makes the folder of a chat again, from its branch. */
  async function restore(place: string, worktree: string): Promise<void> {
    settle(await gitOf(place).restoreWorktree(worktree));
    await project.enterAgain();
  }

  return { isOpen, notes, hushed, settle, make, discard, restore };
});
