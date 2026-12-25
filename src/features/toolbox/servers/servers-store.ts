import { defineStore, storeToRefs } from "pinia";
import { computed, shallowRef, watch } from "vue";
import { useAgentsStore } from "../../chat/agents/agents-store";
import { useProjectStore } from "../../project/project-store";
import { BROWSER, serversApi, type Clash, type Server, type ServerDraft } from "./api";

/** The servers that every agent gets, for the open project. */
export const useServersStore = defineStore("servers", () => {
  const agents = useAgentsStore();
  const { openPath } = storeToRefs(useProjectStore());

  /** Null until they are read. */
  const servers = shallowRef<Server[] | null>(null);
  const clashes = shallowRef<Clash[]>([]);
  const problem = shallowRef("");
  /** Chats that already run do not get the changes. */
  const isChanged = shallowRef(false);

  const textOf = (reason: unknown) => (reason instanceof Error ? reason.message : String(reason));

  const sorted = computed(() =>
    [...(servers.value ?? [])].sort(
      (a, b) =>
        // What the app has by itself comes last.
        Number(a.id === BROWSER) - Number(b.id === BROWSER) ||
        Number(!!b.project) - Number(!!a.project) ||
        a.name.localeCompare(b.name),
    ),
  );

  async function load(): Promise<void> {
    const project = openPath.value;
    if (!project) return;
    try {
      const [list, found] = await Promise.all([
        serversApi.list(project),
        serversApi.clashes(
          project,
          agents.kept.map(({ id }) => id),
        ),
      ]);
      // Another project can be open by now.
      if (project !== openPath.value) return;
      [servers.value, clashes.value, problem.value] = [list, found, ""];
    } catch (reason) {
      problem.value = textOf(reason);
    }
  }

  /** Does it, then shows the new list. Throws what went wrong. */
  async function change<T>(work: Promise<T>): Promise<T> {
    try {
      const result = await work;
      isChanged.value = true;
      return result;
    } finally {
      await load();
    }
  }

  const inProject = () => {
    if (!openPath.value) throw new Error("Open a project first.");
    return openPath.value;
  };

  const save = (id: string | null, draft: ServerDraft) => change(serversApi.save(inProject(), id, draft));
  const remove = (id: string) => change(serversApi.remove(id));
  const importAll = (keys: string[]) => change(serversApi.import(inProject(), keys));
  const signOut = (id: string) => change(serversApi.signOut(id));

  async function setOn({ id }: Server, isOn: boolean): Promise<void> {
    // At once, because it is only a switch.
    servers.value = servers.value?.map((known) => (known.id === id ? { ...known, isOn } : known)) ?? null;
    try {
      await change(serversApi.switch(id, isOn));
    } catch (reason) {
      problem.value = `Could not turn it ${isOn ? "on" : "off"}. ${textOf(reason)}`;
    }
  }

  async function check(id: string): Promise<void> {
    await serversApi.check(inProject(), id);
    await load();
  }

  async function signIn(id: string): Promise<void> {
    await change(serversApi.signIn(id));
    await check(id);
  }

  watch(openPath, () => {
    [servers.value, clashes.value] = [null, []];
    void load();
  });

  return {
    servers: sorted,
    isLoaded: computed(() => servers.value !== null),
    clashes,
    problem,
    isChanged,
    textOf,
    load,
    save,
    remove,
    importAll,
    setOn,
    check,
    signIn,
    signOut,
  };
});
