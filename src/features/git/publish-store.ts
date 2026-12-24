import { defineStore, storeToRefs } from "pinia";
import { computed, reactive } from "vue";
import { useSettingsStore } from "../../lib/settings";
import { gitOf } from "../project/git-api";
import { useGitStore } from "../project/git-store";
import { useProjectStore } from "../project/project-store";
import { publishOf } from "./publish-api";

export interface Notice {
  text: string;
  undo?: () => Promise<void>;
}

/** What goes on in one folder. It stays when the user opens another chat meanwhile. */
interface Work {
  message: string;
  /** Such as "Committing…". Null when nothing goes on. */
  doing: string | null;
  isWriting: boolean;
  problem: string;
  notice: Notice | null;
}

/** Commits what the user chose in the folder of the open chat. */
export const usePublishStore = defineStore("publish", () => {
  const { folder } = storeToRefs(useProjectStore());
  const git = useGitStore();
  const settings = useSettingsStore();

  const byFolder = reactive(new Map<string, Work>());
  function workOf(place: string): Work {
    if (!byFolder.has(place))
      byFolder.set(place, { message: "", doing: null, isWriting: false, problem: "", notice: null });
    return byFolder.get(place)!;
  }
  const work = computed(() => workOf(folder.value ?? ""));

  const textOf = (reason: unknown) => String(reason).replace(/^Git: ((error|fatal): )?/, "");

  /** One thing at a time in a folder. True when it went well. */
  async function run(doing: string, task: (place: string, work: Work) => Promise<Notice | null>): Promise<boolean> {
    const place = folder.value;
    if (!place || work.value.doing) return false;
    const mine = work.value;
    Object.assign(mine, { doing, problem: "", notice: null });
    try {
      mine.notice = await task(place, mine);
      return true;
    } catch (reason) {
      mine.problem = textOf(reason);
      return false;
    } finally {
      mine.doing = null;
      void git.look();
    }
  }

  /** Makes a branch first when it gets a name. It keeps the changes and the new commits. */
  async function branchFor(place: string, newBranch?: string): Promise<string> {
    if (newBranch) await gitOf(place).switch(newBranch, true);
    return newBranch ?? git.head?.branch ?? "";
  }

  function push(newBranch?: string): Promise<boolean> {
    return run("Pushing…", async (place) => {
      const branch = await branchFor(place, newBranch);
      await publishOf(place).push(branch);
      return { text: `Pushed “${branch}”` };
    });
  }

  function commitAndPush(paths: string[], newBranch?: string): Promise<boolean> {
    return run("Committing…", async (place, mine) => {
      const branch = await branchFor(place, newBranch);
      await publishOf(place).commit(branch, paths, mine.message);
      Object.assign(mine, { message: "", doing: "Pushing…" });
      await publishOf(place)
        .push(branch)
        .catch((reason) => Promise.reject(`Committed, but not pushed. ${textOf(reason)}`));
      return { text: `Committed and pushed “${branch}”` };
    });
  }

  function pull(): Promise<boolean> {
    return run("Pulling…", async (place) => {
      await publishOf(place).pull(git.head?.branch ?? "");
      return { text: "Pulled what was new" };
    });
  }

  function commit(paths: string[]): Promise<boolean> {
    const branch = git.head?.branch ?? "";
    return run("Committing…", async (place, mine) => {
      const { message } = mine;
      const name = await publishOf(place).commit(branch, paths, message);
      mine.message = "";
      return {
        text: `Committed ${paths.length === 1 ? "1 file" : `${paths.length} files`}`,
        undo: async () => {
          await publishOf(place).undoCommit(name);
          mine.message ||= message;
        },
      };
    });
  }

  function discard(paths: string[], isNew: (path: string) => boolean): Promise<boolean> {
    return run("Discarding…", async (place) => {
      const tree = await publishOf(place).discard(paths);
      const inTrash = paths.filter(isNew).length;
      const text = `Discarded ${paths.length === 1 ? "1 file" : `${paths.length} files`}`;
      return {
        text: inTrash > 0 ? `${text}. New ones are in the Trash` : text,
        undo: async () => void (await gitOf(place).putBack(paths.map((path) => ({ path, tree })))),
      };
    });
  }

  const undo = () => {
    const undo = work.value.notice?.undo;
    return undo ? run("Taking it back…", async () => (await undo(), null)) : Promise.resolve(false);
  };

  /** Null when it failed. The box puts the text in, so that the user can take it back with the keyboard. */
  async function writeMessage(agent: string, paths: string[]): Promise<string | null> {
    const place = folder.value;
    if (!place || work.value.isWriting) return null;
    const mine = work.value;
    Object.assign(mine, { isWriting: true, problem: "" });
    try {
      const text = await publishOf(place).writeCommit(agent, paths, settings.creditsKraken);
      if (place === folder.value) return text;
      mine.message ||= text;
    } catch (reason) {
      mine.problem = `Could not write a message. ${textOf(reason)}`;
    } finally {
      mine.isWriting = false;
    }
    return null;
  }

  return { work, commit, commitAndPush, push, pull, discard, undo, writeMessage };
});
