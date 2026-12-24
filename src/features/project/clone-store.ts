import { defineStore } from "pinia";
import { computed, shallowRef, watch } from "vue";
import { projectApi, type CloneSnapshot } from "./api";
import { useProjectStore } from "./project-store";

/** Clones that run in the background, so that leaving the page does not hide them. */
export const useCloneStore = defineStore("clone", () => {
  const clones = shallowRef<CloneSnapshot[]>([]);
  const projects = useProjectStore();

  const running = computed(() => clones.value.filter((clone) => clone.phase === "running"));
  /** The one that the page shows: the newest running, or the newest that failed or was cancelled. */
  const active = computed(
    () =>
      running.value[running.value.length - 1] ??
      [...clones.value].reverse().find((clone) => clone.phase === "failed" || clone.phase === "cancelled") ??
      null,
  );

  function upsert(snapshot: CloneSnapshot) {
    const rest = clones.value.filter((clone) => clone.id !== snapshot.id);
    clones.value = [...rest, snapshot].sort((a, b) => a.startedAt - b.startedAt);
  }

  async function start(address: string): Promise<CloneSnapshot | null> {
    const made = await projectApi.cloneStart(address);
    if (made) upsert(made);
    return made;
  }

  async function cancel(id: string): Promise<void> {
    await projectApi.cloneCancel(id);
  }

  async function retry(id: string): Promise<void> {
    upsert(await projectApi.cloneRetry(id));
  }

  async function discard(id: string): Promise<void> {
    await projectApi.cloneDiscard(id);
    clones.value = clones.value.filter((clone) => clone.id !== id);
  }

  /** Opens the project that the clone made, and forgets the clone. */
  async function open(id: string): Promise<void> {
    const clone = clones.value.find((one) => one.id === id);
    if (!clone) return;
    await projects.open(clone.destination);
    if (projects.openPath === clone.destination) await discard(id);
  }

  // A finished clone adds a project, so the list is read again.
  const handled = new Set<string>();
  watch(
    () => clones.value,
    async (list) => {
      for (const clone of list) {
        if (clone.phase !== "done") handled.delete(`${clone.id}:${clone.startedAt}`);
      }
      const done = list.filter((clone) => clone.phase === "done" && !handled.has(`${clone.id}:${clone.startedAt}`));
      if (done.length === 0) return;
      done.forEach((clone) => handled.add(`${clone.id}:${clone.startedAt}`));
      await projects.refresh().catch((reason) => console.warn("Could not read the projects.", reason));
      for (const clone of done) {
        // The page that started it opens it at once. Otherwise the sidebar offers it.
        if (projects.isCloning || !projects.openPath) {
          await open(clone.id);
          if (projects.isCloning) projects.isCloning = false;
        }
      }
    },
  );

  projectApi
    .onClones((list) => {
      clones.value = list;
    })
    .catch((reason) => console.warn("Could not listen for clones.", reason));
  void projectApi
    .cloneList()
    .then((list) => (clones.value = list))
    .catch((reason) => console.warn("Could not read the clones.", reason));

  return { clones, running, active, start, cancel, retry, discard, open };
});
