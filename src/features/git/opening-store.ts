import { defineStore } from "pinia";
import { shallowRef } from "vue";
import { publishOf } from "./publish-api";

interface Wanted {
  /** The path of the project. */
  project: string;
  number: number;
}

/** A pull request that gets its worktree and its chat. It goes on when the user looks at something else. */
export const useOpeningStore = defineStore("opening", () => {
  const now = shallowRef<Wanted | null>(null);
  const isStopping = shallowRef(false);
  const failed = shallowRef<(Wanted & { reason: string }) | null>(null);

  /** One at a time. True when it went well. */
  async function run(wanted: Wanted, work: () => Promise<void>): Promise<boolean> {
    if (now.value) return false;
    [now.value, failed.value, isStopping.value] = [wanted, null, false];
    try {
      await work();
      return true;
    } catch (reason) {
      const text = String(reason).replace(/^(Error|GitHub|Git: (error|fatal)|Git): /, "");
      if (!isStopping.value || text !== "Stopped.") failed.value = { ...wanted, reason: text };
      return false;
    } finally {
      now.value = null;
    }
  }

  async function stop(): Promise<void> {
    if (!now.value) return;
    isStopping.value = true;
    await publishOf(`${now.value.project}#${now.value.number}`).stop();
  }

  return { now, isStopping, failed, run, stop };
});
