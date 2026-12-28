import { defineStore, storeToRefs } from "pinia";
import { computed, shallowReactive, shallowRef, watch } from "vue";
import { useSettingsStore } from "../../lib/settings";
import { useChatsStore } from "../chat/chats-store";
import { useProjectStore } from "../project/project-store";
import { shortAddress } from "./address";
import { webApi, type AgentStep, type Step, type WebEvent } from "./api";

const KEY = "kraken.web";

/** Logins, cookies and a cache of its own. Every project has all of them. */
export interface WebProfile {
  /** `null` is the first one, which always stays. */
  id: string | null;
  name: string;
}

const FIRST: WebProfile = { id: null, name: "Default" };

export interface WebPage {
  id: string;
  project: string;
  profile: string | null;
  /** Empty until the user goes somewhere. */
  url: string;
  title: string;
  isLoading: boolean;
  canGoBack: boolean;
  canGoForward: boolean;
  /** Why it does not show. */
  problem: string | null;
  /** The browser of an agent, and not a page of the user. It is there while that browser is open. */
  agent?: { chat: string; port: number };
}

type Saved = Pick<WebPage, "id" | "project" | "profile" | "url" | "title">;

interface SavedWeb {
  pages: Saved[];
  active: [string, string][];
  profiles: WebProfile[];
  chosen: [string, string | null][];
}

function readSaved(): SavedWeb {
  const list = (value: unknown) => (Array.isArray(value) ? value : []);
  let saved: Partial<Record<keyof SavedWeb, unknown>> = {};
  try {
    saved = JSON.parse(localStorage.getItem(KEY) ?? "{}") ?? {};
  } catch {
    // A damaged list of tabs is not worth an error. Start without them.
  }
  return {
    // Those from before there were profiles name none.
    pages: list(saved.pages).map((page: Saved) => ({ ...page, profile: page.profile ?? null })),
    active: list(saved.active),
    profiles: list(saved.profiles),
    chosen: list(saved.chosen),
  };
}

const fresh = (page: Saved): WebPage => ({
  ...page,
  isLoading: false,
  canGoBack: false,
  canGoForward: false,
  problem: null,
});

export const titleOf = (page: WebPage) =>
  (!page.problem && page.title) || shortAddress(page.url) || (page.agent ? "Agent’s browser" : "New page");

/** The page that shows the browser of a chat. */
export const agentPageId = (chat: string) => `agent:${chat}`;

/** The pages live in the Rust process. They load when the user first looks at them. */
export const useWebStore = defineStore("web", () => {
  const settings = useSettingsStore();
  const chats = useChatsStore();
  const saved = readSaved();
  const all = shallowReactive(new Map(saved.pages.map((page) => [page.id, fresh(page)])));
  /** The page in front of each project. */
  const activeIds = shallowReactive(new Map(saved.active));
  const added = shallowRef(saved.profiles);
  const profiles = computed(() => [FIRST, ...added.value]);
  /** What the user chose last in each project, for its next page. */
  const chosen = shallowReactive(new Map(saved.chosen));
  const { openPath } = storeToRefs(useProjectStore());
  /** Those that the right sidebar shows. The center goes to another one. */
  const aside = shallowReactive(new Set<string>());
  /** Those of the open project that the center can show. */
  const pages = computed(() =>
    [...all.values()].filter(({ id, project }) => project === openPath.value && !aside.has(id)),
  );
  const active = computed(() => all.get(activeIds.get(openPath.value ?? "") ?? "") ?? null);
  /** That of a page. Without one, that of the next new page. */
  function profileOf(page: WebPage | null): WebProfile {
    const id = page ? page.profile : chosen.get(openPath.value ?? "");
    return profiles.value.find((profile) => profile.id === id) ?? FIRST;
  }
  /** Whether the Web view is in front. The app tells. */
  const isShown = shallowRef(false);
  /** The page that the right sidebar shows, while it stands still. The app tells. */
  const besideId = shallowRef<string | null>(null);
  /** The user comes to the settings for the profiles. */
  const isManaging = shallowRef(false);
  /** A key that was pressed in a page and is for the app. */
  const pressed = shallowRef<{ id: string; code: string } | null>(null);
  /** Those that the Rust process has. */
  const opened = new Map<string, Promise<boolean>>();

  watch([all, activeIds, added, chosen], () => {
    // The browser of an agent ends with the app.
    const isLasting = (id: string) => !all.get(id)?.agent;
    const kept: SavedWeb = {
      pages: [...all.values()]
        .filter(({ id }) => isLasting(id))
        .map(({ id, project, profile, url, title }) => ({ id, project, profile, url, title })),
      active: [...activeIds].filter(([, id]) => isLasting(id)),
      profiles: added.value,
      chosen: [...chosen],
    };
    localStorage.setItem(KEY, JSON.stringify(kept));
  });

  function update(id: string, change: Partial<WebPage>) {
    const page = all.get(id);
    if (page) all.set(id, { ...page, ...change });
  }

  /** What an agent opened. The chats tell which of them have a browser now. */
  watch(
    () => chats.allChats().flatMap(({ id, project, browser }) => (browser ? [{ id, project, port: browser }] : [])),
    (open) => {
      const ids = new Set(open.map(({ id }) => agentPageId(id)));
      for (const page of [...all.values()]) if (page.agent && !ids.has(page.id)) forget(page);
      for (const { id: chat, project, port } of open) {
        const id = agentPageId(chat);
        const page = all.get(id) ?? fresh({ id, project, profile: null, url: "", title: "" });
        if (page.agent?.port === port && page.project === project) continue;
        all.set(id, { ...page, project, canGoBack: true, canGoForward: true, agent: { chat, port } });
        // Else the view would be empty while there is something to see.
        if (!activeIds.has(project) && !aside.has(id)) activeIds.set(project, id);
      }
    },
  );

  /** What the live picture of an agent's browser says about its page. */
  const tellAgent = (id: string, url: string, title: string) => update(id, { url, title, problem: null });

  async function stepAgent(id: string, port: number, step: AgentStep) {
    update(id, { problem: null, isLoading: true });
    await webApi.stepAgent(port, step).catch((reason) => update(id, { problem: String(reason) }));
    update(id, { isLoading: false });
  }

  const fail = (id: string) => (reason: unknown) => update(id, { problem: String(reason), isLoading: false });

  /** Makes the page if it is not there. Tells whether it did. */
  function ensure(id: string, url: string): Promise<boolean> {
    let opening = opened.get(id);
    if (opening) return opening.then(() => false);
    opening = webApi.open(id, url, all.get(id)?.profile ?? null);
    opened.set(id, opening);
    opening.catch(() => opened.delete(id));
    return opening;
  }

  /** The engine does not tell that a page cannot be reached, so the app looks too. */
  function probe(id: string, url: string) {
    webApi.probe(url).catch((reason) => {
      const page = all.get(id);
      if (page?.isLoading && page.url === url) fail(id)(reason);
    });
  }

  async function go(id: string, url: string) {
    const { agent } = all.get(id) ?? {};
    if (agent) return stepAgent(id, agent.port, { type: "go", url });
    update(id, { url, problem: null, isLoading: true });
    probe(id, url);
    try {
      if (!(await ensure(id, url))) await webApi.go(id, url);
    } catch (reason) {
      fail(id)(reason);
    }
  }

  /** Before a page is shown for the first time since the start. */
  async function load(id: string) {
    const page = all.get(id);
    if (!page?.url || page.agent || opened.has(id)) return;
    update(id, { isLoading: true });
    probe(id, page.url);
    try {
      // It stayed when only the page of the app loaded again.
      if (!(await ensure(id, page.url))) update(id, { isLoading: false });
    } catch (reason) {
      fail(id)(reason);
    }
  }

  async function step(id: string, step: Step) {
    const page = all.get(id);
    if (page?.agent) return stepAgent(id, page.agent.port, { type: step });
    if (!page?.url) return;
    if (page.problem && step === "reload") return go(id, page.url);
    if (page.problem && step === "back") {
      // The engine never left the page before the one that failed.
      const before = await webApi.look(id).catch(() => null);
      if (before?.url) return update(id, { url: before.url, problem: null });
    }
    update(id, { problem: null });
    await webApi.step(id, step).catch(fail(id));
  }

  async function look(id: string) {
    const page = all.get(id);
    if (!page || page.problem || !opened.has(id)) return;
    try {
      const { url, canGoBack, canGoForward } = await webApi.look(id);
      const now = all.get(id);
      // It went elsewhere meanwhile.
      if (!now || now.url !== page.url || now.problem) return;
      const next = now.isLoading ? now.url : (url ?? now.url);
      if (next !== now.url || canGoBack !== now.canGoBack || canGoForward !== now.canGoForward)
        update(id, { url: next, canGoBack, canGoForward });
    } catch {
      // It is still opening, or was closed. The next look tells.
    }
  }

  /** The page that takes the place of another in the center. */
  function leaveCenter({ id, project }: WebPage) {
    if (activeIds.get(project) !== id) return;
    const ids = [...all.values()].filter((page) => page.project === project).map(({ id }) => id);
    const index = ids.indexOf(id);
    const isFree = (other: string) => other !== id && !aside.has(other);
    const next = ids.slice(index).find(isFree) ?? ids.slice(0, index).reverse().find(isFree);
    if (next) activeIds.set(project, next);
    else activeIds.delete(project);
  }

  function setAside(id: string) {
    const page = all.get(id);
    if (!page) return;
    leaveCenter(page);
    aside.add(id);
  }

  /** `isAside` opens it in the right sidebar. */
  function create(url = settings.webHome, isAside = false): string | undefined {
    const project = openPath.value;
    if (!project) return;
    const id = crypto.randomUUID();
    all.set(id, fresh({ id, project, profile: profileOf(isAside ? null : active.value).id, url: "", title: "" }));
    if (isAside) aside.add(id);
    else activeIds.set(project, id);
    if (url) void go(id, url);
    return id;
  }

  function activate(id: string) {
    const page = all.get(id);
    if (!page) return;
    aside.delete(id);
    activeIds.set(page.project, id);
  }

  async function close(id: string) {
    const page = all.get(id);
    if (!page) return;
    if (page.agent) {
      await webApi.closeAgent(page.agent.port);
      // The agent opens it again when it needs it.
      return chats.dropBrowser(page.agent.chat);
    }
    forget(page);
    await leave(id);
  }

  function forget(page: WebPage) {
    leaveCenter(page);
    all.delete(page.id);
    aside.delete(page.id);
  }

  /** Closes what the Rust process has of a page. */
  async function leave(id: string) {
    const opening = opened.get(id);
    opened.delete(id);
    // One that never opened has nothing to close.
    if (
      await opening?.then(
        () => true,
        () => false,
      )
    )
      await webApi.close(id);
  }

  /** Loads a page again with the logins of another profile. */
  async function useProfile(id: string | null, page: WebPage | null) {
    const project = openPath.value;
    if (!project) return;
    chosen.set(project, id);
    if (!page || page.agent || page.profile === id) return;
    // The engine cannot change it in a page that is there, so a new one takes its place in the list.
    const next = fresh({ id: crypto.randomUUID(), project, profile: id, url: page.url, title: page.title });
    const rows = [...all.values()].map((row) => (row.id === page.id ? next : row));
    all.clear();
    for (const row of rows) all.set(row.id, row);
    if (aside.delete(page.id)) aside.add(next.id);
    else activeIds.set(project, next.id);
    await leave(page.id);
  }

  function addProfile(): string {
    const names = new Set(profiles.value.map(({ name }) => name));
    let number = profiles.value.length + 1;
    while (names.has(`Profile ${number}`)) number += 1;
    const id = crypto.randomUUID();
    added.value = [...added.value, { id, name: `Profile ${number}` }];
    return id;
  }

  function renameProfile(id: string, name: string) {
    added.value = added.value.map((profile) => (profile.id === id ? { id, name } : profile));
  }

  /** Its pages close first. The profile stays in the list until its logins are really gone. */
  async function removeProfile(id: string) {
    const own = [...all.values()].filter((page) => page.profile === id);
    await Promise.all(own.map((page) => close(page.id)));
    await webApi.removeProfile(id);
    for (const [project, profile] of chosen) if (profile === id) chosen.delete(project);
    added.value = added.value.filter((profile) => profile.id !== id);
  }

  function handle(event: WebEvent) {
    if (event.type === "key") {
      pressed.value = { id: event.id, code: event.code };
      return;
    }
    const page = all.get(event.id);
    if (!page) return;
    if (event.type === "wanted") {
      // Only a page that the user looks at may open another one.
      if (besideId.value === event.id) create(event.url, true);
      else if (isShown.value && active.value?.id === event.id) create(event.url);
    } else if (event.type === "title") update(event.id, { title: event.title });
    else if (event.type === "problem") update(event.id, { problem: event.message });
    else update(event.id, { url: event.url || page.url, isLoading: event.type === "loading", problem: null });
  }

  void webApi.onEvent(handle);
  const report = (error: unknown) => console.error("Could not hide a page.", error);
  // Here, because the view can be gone before it looks again.
  const inCenter = computed(() => (isShown.value ? active.value?.id : null));
  const hide = (_: unknown, id?: string | null) => void (id && opened.has(id) && webApi.hide(id).catch(report));
  watch(inCenter, hide, { flush: "sync" });
  watch(besideId, hide, { flush: "sync" });
  // After a reload of the app's own page, one can still lie above it.
  void webApi.hideAll().catch(report);

  return {
    /** Those of the open project. */
    pages,
    active,
    pageOf: (id: string) => all.get(id) ?? null,
    aside,
    setAside,
    besideId,
    besidePages: computed(() =>
      [...all.values()].filter(({ id, project }) => project === openPath.value && aside.has(id)),
    ),
    tellAgent,
    showAgentTab: (id: string, port: number, tab: string) => stepAgent(id, port, { type: "showTab", tab }),
    closeAgentTab: (id: string, port: number, tab: string) => stepAgent(id, port, { type: "closeTab", tab }),
    profiles,
    profileOf,
    useProfile,
    addProfile,
    renameProfile,
    removeProfile,
    isManaging,
    isShown,
    pressed,
    create,
    activate,
    go,
    load,
    step,
    look,
    close,
    /** For a project that leaves the list. */
    closeAll: async (project: string) => {
      // The browser of an agent closes with its chat.
      const own = [...all.values()].filter((page) => page.project === project && !page.agent);
      await Promise.all(own.map(({ id }) => close(id)));
    },
  };
});
