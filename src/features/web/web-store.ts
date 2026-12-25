import { defineStore, storeToRefs } from "pinia";
import { computed, shallowReactive, shallowRef, watch } from "vue";
import { useSettingsStore } from "../../lib/settings";
import { useProjectStore } from "../project/project-store";
import { shortAddress } from "./address";
import { webApi, type Step, type WebEvent } from "./api";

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

export const titleOf = (page: WebPage) => (!page.problem && page.title) || shortAddress(page.url) || "New page";

/** The pages live in the Rust process. They load when the user first looks at them. */
export const useWebStore = defineStore("web", () => {
  const settings = useSettingsStore();
  const saved = readSaved();
  const all = shallowReactive(new Map(saved.pages.map((page) => [page.id, fresh(page)])));
  /** The page in front of each project. */
  const activeIds = shallowReactive(new Map(saved.active));
  const added = shallowRef(saved.profiles);
  const profiles = computed(() => [FIRST, ...added.value]);
  /** What the user chose last in each project, for its next page. */
  const chosen = shallowReactive(new Map(saved.chosen));
  const { openPath } = storeToRefs(useProjectStore());
  const pages = computed(() => [...all.values()].filter(({ project }) => project === openPath.value));
  const active = computed(() => all.get(activeIds.get(openPath.value ?? "") ?? "") ?? null);
  /** That of the page in front, and of the next new one. */
  const profile = computed(() => {
    const id = active.value ? active.value.profile : chosen.get(openPath.value ?? "");
    return profiles.value.find((profile) => profile.id === id) ?? FIRST;
  });
  /** Whether the Web view is in front. The app tells. */
  const isShown = shallowRef(false);
  /** The user comes to the settings for the profiles. */
  const isManaging = shallowRef(false);
  /** A key that was pressed in a page and is for the app. */
  const pressed = shallowRef<{ code: string } | null>(null);
  /** Those that the Rust process has. */
  const opened = new Map<string, Promise<boolean>>();

  watch([all, activeIds, added, chosen], () => {
    const kept: SavedWeb = {
      pages: [...all.values()].map(({ id, project, profile, url, title }) => ({ id, project, profile, url, title })),
      active: [...activeIds],
      profiles: added.value,
      chosen: [...chosen],
    };
    localStorage.setItem(KEY, JSON.stringify(kept));
  });

  function update(id: string, change: Partial<WebPage>) {
    const page = all.get(id);
    if (page) all.set(id, { ...page, ...change });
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
    if (!page?.url || opened.has(id)) return;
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

  function create(url = settings.webHome) {
    const project = openPath.value;
    if (!project) return;
    const id = crypto.randomUUID();
    all.set(id, fresh({ id, project, profile: profile.value.id, url: "", title: "" }));
    activeIds.set(project, id);
    if (url) void go(id, url);
  }

  function activate(id: string) {
    const page = all.get(id);
    if (page) activeIds.set(page.project, id);
  }

  async function close(id: string) {
    const page = all.get(id);
    if (!page) return;
    const ids = [...all.values()].filter(({ project }) => project === page.project).map(({ id }) => id);
    all.delete(id);
    if (activeIds.get(page.project) === id) {
      const index = ids.indexOf(id);
      const next = ids[index + 1] ?? ids[index - 1];
      if (next) activeIds.set(page.project, next);
      else activeIds.delete(page.project);
    }
    await leave(id);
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

  /** Loads the page in front again with the logins of another profile. */
  async function useProfile(id: string | null) {
    const project = openPath.value;
    if (!project) return;
    chosen.set(project, id);
    const page = active.value;
    if (!page || page.profile === id) return;
    // The engine cannot change it in a page that is there, so a new one takes its place in the list.
    const next = fresh({ id: crypto.randomUUID(), project, profile: id, url: page.url, title: page.title });
    const rows = [...all.values()].map((row) => (row.id === page.id ? next : row));
    all.clear();
    for (const row of rows) all.set(row.id, row);
    activeIds.set(project, next.id);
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
      pressed.value = { code: event.code };
      return;
    }
    const page = all.get(event.id);
    if (!page) return;
    if (event.type === "wanted") {
      // Only a page that the user looks at may open another one.
      if (isShown.value && active.value?.id === event.id) create(event.url);
    } else if (event.type === "title") update(event.id, { title: event.title });
    else if (event.type === "problem") update(event.id, { problem: event.message });
    else update(event.id, { url: event.url || page.url, isLoading: event.type === "loading", problem: null });
  }

  void webApi.onEvent(handle);
  const hide = () => webApi.hideAll().catch((error: unknown) => console.error("Could not hide the pages.", error));
  // Here, because the view can be gone before it looks again.
  watch(isShown, (isShown) => !isShown && void hide(), { flush: "sync" });
  // After a reload of the app's own page, one can still lie above it.
  void hide();

  return {
    /** Those of the open project. */
    pages,
    active,
    profiles,
    profile,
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
      const own = [...all.values()].filter((page) => page.project === project);
      await Promise.all(own.map(({ id }) => close(id)));
    },
  };
});
