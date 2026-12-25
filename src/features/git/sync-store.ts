import { defineStore, storeToRefs } from "pinia";
import { computed, shallowReactive, shallowRef, watch } from "vue";
import { useGitStore } from "../project/git-store";
import { useProjectStore } from "../project/project-store";
import { publishOf, type Sync } from "./publish-api";

const MINUTE = 60_000;
const FETCH_EVERY = 2 * MINUTE;
const LONGEST_WAIT = 15 * MINUTE;

/** What the open branch and the one on the server do not share. */
export const useSyncStore = defineStore("sync", () => {
  const { folder } = storeToRefs(useProjectStore());
  const git = useGitStore();
  const { head } = storeToRefs(git);
  /** Null when the folder is not in Git, or before it is known. */
  const sync = shallowRef<Sync | null>(null);

  async function look(): Promise<void> {
    const place = folder.value;
    if (!place || !head.value) return void (sync.value = null);
    const found = await publishOf(place)
      .sync()
      .catch((reason) => {
        console.error("Could not compare the branch with the server.", reason);
        return null;
      });
    if (place === folder.value) sync.value = found;
  }

  // Quietly. A server that does not answer, or wants a password, is asked less and less.
  const nextAt = new Map<string, number>();
  /** The folders whose server did not answer, and how often. */
  const failures = shallowReactive(new Map<string, number>());
  const reached = (place: string) => void failures.delete(place);
  async function fetch(): Promise<void> {
    const place = folder.value;
    if (!place || !sync.value?.remote || !document.hasFocus() || Date.now() < (nextAt.get(place) ?? 0)) return;
    nextAt.set(place, Date.now() + LONGEST_WAIT);
    let wait = FETCH_EVERY;
    try {
      await publishOf(place).fetch();
      reached(place);
      if (place === folder.value) await look();
    } catch (reason) {
      const count = (failures.get(place) ?? 0) + 1;
      failures.set(place, count);
      wait = Math.min(LONGEST_WAIT, FETCH_EVERY * 2 ** count);
      console.warn("Could not look at the server of the repository.", reason);
    }
    nextAt.set(place, Date.now() + wait);
  }

  watch(folder, () => (sync.value = null), { flush: "sync" });
  // The branch is read again after every change, so this is too.
  watch(head, () => void look().then(fetch), { immediate: true });
  window.setInterval(() => void fetch(), MINUTE / 2);

  /** So what is new there is not known. */
  const isUnreachable = computed(() => failures.has(folder.value ?? ""));

  return { sync, look, isUnreachable, reached };
});
