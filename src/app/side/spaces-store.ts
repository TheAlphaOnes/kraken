import { defineStore, storeToRefs } from "pinia";
import { computed, nextTick, shallowReactive, shallowRef, watch } from "vue";
import { useChatsStore } from "../../features/chat/chats-store";
import { useDrawingsStore } from "../../features/diagrams/drawings-store";
import { useOpenFilesStore } from "../../features/editor/open-files-store";
import { baseName, useProjectStore } from "../../features/project/project-store";
import { titleOf as terminalTitle, useTerminalsStore } from "../../features/terminal/terminals-store";
import { agentPageId, titleOf as pageTitle, useWebStore } from "../../features/web/web-store";
import type { ViewId } from "../views";
import { SIDE_APPS, homeOf, sideApp, type Mark, type SideAppId } from "./side-apps";

/** An app that the user opened in the right sidebar. The same app can be there several times. */
export interface Space {
  id: string;
  app: SideAppId;
  /** The project that it belongs to, or the worktree. */
  place: string;
  /** What it shows, such as the path of a file. Null while it shows its list, or when it has nothing to choose. */
  target: string | null;
}

/** The first space. It shows what belongs to the view in the center, and is always there. */
export const HOME = "home";
/** The scratchpad, second beside every view that has a list of its own. */
export const NOTES = "notes";

const KEY = "kraken.spaces";

/** Apps whose things are in one place at a time. Their stores know which ones stand aside. */
type MovableApp = "chat" | "files" | "terminal" | "web" | "draw";

function readSaved(): { spaces: Space[]; fronts: [ViewId, string][] } {
  try {
    const { spaces, fronts } = JSON.parse(localStorage.getItem(KEY) ?? "{}");
    const isKnown = ({ app }: Space) => SIDE_APPS.some(({ id }) => id === app);
    return { spaces: Array.isArray(spaces) ? spaces.filter(isKnown) : [], fronts: Array.isArray(fronts) ? fronts : [] };
  } catch {
    return { spaces: [], fronts: [] }; // Damaged, so only the first space is there.
  }
}

export const useSpacesStore = defineStore("spaces", () => {
  const { openPath, folder, places } = storeToRefs(useProjectStore());
  const chats = useChatsStore();
  const openFiles = useOpenFilesStore();
  const terminals = useTerminalsStore();
  const web = useWebStore();
  const drawings = useDrawingsStore();

  /** The view in the center. */
  const area = shallowRef<ViewId>("agent");
  const saved = readSaved();
  const all = shallowRef(saved.spaces);
  /** Each view remembers the space that is in front beside it. */
  const fronts = shallowReactive(new Map(saved.fronts));
  /** Those that the user closed. They go when they are out of sight. */
  const leaving = shallowRef<string[]>([]);
  const problem = shallowRef<string | null>(null);

  const isInFolder = (app: SideAppId) => app === "files" || app === "changes" || app === "terminal";
  const placeOf = (app: SideAppId) => (isInFolder(app) ? folder.value : openPath.value);
  /** Those of the open project. */
  const spaces = computed(() => all.value.filter(({ app, place }) => place === placeOf(app)));
  const kept = computed(() => spaces.value.filter(({ id }) => !leaving.value.includes(id)));

  /** Those that are always there. */
  const fixed = computed(() => (homeOf(area.value).id === "notes" ? [HOME] : [HOME, NOTES]));

  const front = computed({
    get: () => {
      const id = fronts.get(area.value);
      return id && [...fixed.value, ...kept.value.map(({ id }) => id)].includes(id) ? id : HOME;
    },
    set: (id) => void fronts.set(area.value, id),
  });
  const frontSpace = computed(() => spaces.value.find(({ id }) => id === front.value) ?? null);

  /** Goes up when the user opened something here, so the sidebar has to be open too. */
  const opened = shallowRef(0);
  /** The one that was just opened. Only that one may take the focus. */
  const fresh = shallowRef<string | null>(null);

  function add(app: SideAppId, place: string, target: string | null = null): void {
    const space = { id: crypto.randomUUID(), app, place, target };
    all.value = [...all.value, space];
    if (place === placeOf(app)) bringToFront(space.id);
  }

  /** An agent opens something. The user may be writing, so the focus stays. */
  let isQuiet = false;

  function bringToFront(id: string): void {
    fresh.value = isQuiet ? null : id;
    front.value = id;
    opened.value++;
  }

  const change = (id: string, target: string | null) =>
    (all.value = all.value.map((space) => (space.id === id ? { ...space, target } : space)));

  /** Takes a space away. What it showed is not touched. */
  function drop({ id }: Space): void {
    if (leaving.value.includes(id)) return;
    const index = kept.value.findIndex((space) => space.id === id);
    if (front.value !== id) return remove([id]);
    front.value = kept.value[index - 1]?.id ?? kept.value[index + 1]?.id ?? HOME;
    leaving.value = [...leaving.value, id];
  }

  function remove(ids: string[]): void {
    const gone = all.value.filter(({ id }) => ids.includes(id));
    all.value = all.value.filter(({ id }) => !ids.includes(id));
    leaving.value = leaving.value.filter((id) => !ids.includes(id));
    // Only now, so that a side chat is there until it is out of sight.
    for (const { app, target } of gone) if (app === "chat" && target !== null) chats.endAside(target);
  }

  // What stands aside. The stores can also change it, such as when a shell ends or the user moves something.

  const ASIDE: Record<MovableApp, () => string[]> = {
    chat: () => [...chats.aside],
    files: () => [...openFiles.aside],
    terminal: () => [...terminals.aside].map(String),
    web: () => [...web.aside],
    draw: () => [...drawings.aside],
  };
  const MOVABLE = Object.keys(ASIDE) as MovableApp[];
  const isMovable = (app: SideAppId): app is MovableApp => app in ASIDE;
  /** The path of a file alone says too little, because each worktree has it. */
  const keyOf = ({ app, place, target }: Space) => (app === "files" && target ? `${place}/${target}` : target);

  for (const space of saved.spaces) {
    const key = keyOf(space);
    if (key === null) continue;
    if (space.app === "chat") chats.aside.add(key);
    else if (space.app === "files") openFiles.aside.add(key);
    else if (space.app === "draw") drawings.aside.add(key);
    else if (space.app === "web" && web.pageOf(key)) web.setAside(key);
    else if (isMovable(space.app)) remove([space.id]);
  }

  function ownerOf(app: MovableApp, key: string): string | null | undefined {
    if (app === "files") return folder.value;
    if (app === "terminal") return terminals.tabOf(Number(key))?.project;
    if (app === "web") return web.pageOf(key)?.project;
    if (app === "draw") return drawings.drawingOf(key)?.project;
    // Beside the project that is open, also when it is the chat of another one.
    return openPath.value;
  }

  for (const app of MOVABLE) {
    watch(ASIDE[app], (now, before) => {
      const added = now.filter((key) => !before.includes(key));
      const gone = before.filter((key) => !now.includes(key));
      const holds = (key: string) => all.value.find((space) => space.app === app && keyOf(space) === key);
      for (const key of added) {
        const place = ownerOf(app, key);
        if (!place) continue;
        const target = app === "files" ? key.slice(place.length + 1) : key;
        // One that took the place of another, such as after a new name, or that was chosen in the list of its app.
        const list = frontSpace.value;
        const taken = holds(gone.shift() ?? "") ?? (list?.app === app && list.target === null ? list : undefined);
        if (taken) change(taken.id, target);
        else if (!holds(key)) add(app, place, target);
      }
      for (const key of gone) {
        const space = holds(key);
        if (space) drop(space);
      }
    });
  }

  // What the user does

  /** `project` is for a chat of another one. */
  async function open(app: SideAppId, project?: string): Promise<void> {
    const place = placeOf(app);
    problem.value = null;
    if (!place) return;
    if (app === "terminal") {
      await terminals.openAside().catch((reason) => (problem.value = `No terminal was opened. ${String(reason)}`));
    } else if (app === "web") web.create(undefined, true);
    else if (app === "chat") chats.createAside(project ?? place);
    else {
      const known = sideApp(app).isSingle && kept.value.find((space) => space.app === app);
      if (known) bringToFront(known.id);
      else add(app, place);
    }
  }

  /** Shows something without the focus: `work` puts it aside, and `key` is what the space then holds. */
  async function show(app: MovableApp, work: () => unknown, key: () => string): Promise<void> {
    isQuiet = true;
    try {
      await work();
      await nextTick(); // The spaces follow what stands aside.
      const space = kept.value.find((space) => space.app === app && keyOf(space) === key());
      if (space && front.value !== space.id) bringToFront(space.id);
      else opened.value++;
    } finally {
      isQuiet = false;
    }
  }

  /** The browser of an agent, beside its chat. */
  function showAgentBrowser(chat: string): Promise<void> {
    const id = agentPageId(chat);
    return show(
      "web",
      () => web.setAside(id),
      () => id,
    );
  }

  async function showChanges(): Promise<void> {
    isQuiet = true;
    await open("changes").finally(() => (isQuiet = false));
  }

  /** An agent opens a single app, such as the simulator. The focus stays where the user has it. */
  async function showApp(app: SideAppId): Promise<void> {
    isQuiet = true;
    await open(app).finally(() => (isQuiet = false));
  }

  /** Back to the list of a space. */
  function goBack(space: Space): void {
    const { app, target } = space;
    change(space.id, null);
    if (target === null) return;
    if (app === "files") openFiles.closeAside(target);
    else if (app === "draw") drawings.aside.delete(target);
  }

  /** A terminal, a page and a side chat end with their space. A chat, a drawing and what was not saved stay. */
  function close(space: Space): void {
    const { app, target } = space;
    if (target === null) return drop(space);
    if (app === "terminal") return void terminals.requestClose(Number(target));
    if (app === "web") return void web.close(target).catch((reason) => (problem.value = String(reason)));
    drop(space);
    if (app === "files") openFiles.closeAside(target);
    else if (app === "draw") drawings.aside.delete(target);
    else if (app === "chat") chats.aside.delete(target);
  }

  /** Shows it in the center, and tells which view does. */
  function moveToCenter(space: Space): ViewId | undefined {
    const { app, target } = space;
    drop(space);
    if (target !== null) {
      if (app === "files") openFiles.activate(target);
      else if (app === "terminal") terminals.activate(Number(target));
      else if (app === "web") web.activate(target);
      else if (app === "draw") drawings.open(target);
      else if (app === "chat") chats.open(target);
    }
    return sideApp(app).view;
  }

  /** What the center shows and the user can take here. */
  const inCenter = computed<{ app: MovableApp; title: string; move: () => void } | null>(() => {
    if (area.value === "agent") {
      const chat = chats.active;
      if (!chat?.messages.length) return null;
      return { app: "chat", title: chat.title, move: () => chats.setAside(chat.id) };
    }
    if (area.value === "editor") {
      const path = openFiles.activePath;
      return path ? { app: "files", title: baseName(path), move: () => void openFiles.openAside(path) } : null;
    }
    if (area.value === "terminal") {
      const id = terminals.activeId;
      const tab = id === null ? undefined : terminals.tabOf(id);
      return tab ? { app: "terminal", title: terminalTitle(tab), move: () => terminals.setAside(tab.id) } : null;
    }
    if (area.value === "web") {
      const page = web.active;
      return page?.url ? { app: "web", title: pageTitle(page), move: () => web.setAside(page.id) } : null;
    }
    const drawing = area.value === "graph" ? drawings.active : null;
    if (!drawing || drawing.version === null) return null;
    return { app: "draw", title: drawing.name, move: () => drawings.setAside(drawing.id) };
  });

  function titleOf({ app, target }: Space): string {
    const { label } = sideApp(app);
    if (target === null) return label;
    if (app === "files") return baseName(target);
    if (app === "terminal") {
      const tab = terminals.tabOf(Number(target));
      return tab ? terminalTitle(tab) : label;
    }
    if (app === "web") {
      const page = web.pageOf(target);
      return page ? pageTitle(page) : label;
    }
    if (app === "draw") return drawings.drawingOf(target)?.name ?? label;
    return chats.chatOf(target)?.title || "New chat";
  }

  /** Whether it works, or wants the user. */
  function markOf({ app, target }: Space): Mark | undefined {
    if (target === null) return undefined;
    if (app === "terminal") return terminals.tabOf(Number(target))?.failed ? "failed" : undefined;
    const chat = app === "chat" ? chats.chatOf(target) : null;
    if (!chat) return undefined;
    if (chats.isWaiting(chat)) return "needs";
    return chat.unseen ?? (chat.isWorking ? "working" : undefined);
  }

  /** The name of its project, when that is not the open one. */
  function strangerOf({ app, target }: Space): string | undefined {
    const project = app === "chat" && target !== null ? chats.chatOf(target)?.project : undefined;
    if (!project || project === openPath.value) return undefined;
    return places.value.find(({ path }) => path === project)?.name ?? baseName(project);
  }

  /** Puts a space before or after another one. Those of other projects stay where they are between them. */
  function place(id: string, side: "before" | "after", other: string): void {
    const moved = all.value.find((space) => space.id === id);
    const rest = all.value.filter((space) => space !== moved);
    const index = rest.findIndex((space) => space.id === other);
    // One of them can close while the user drags.
    if (!moved || index < 0) return;
    rest.splice(index + (side === "after" ? 1 : 0), 0, moved);
    all.value = rest;
  }

  function step(by: number): void {
    const ids = [...fixed.value, ...kept.value.map(({ id }) => id)];
    const next = ids[ids.indexOf(front.value) + by];
    if (next) front.value = next;
  }

  // What the sidebar tells

  /** The space that stands still. A terminal, a page and a drawing are there only then. */
  const settled = shallowRef<string | null>(null);
  const isMoving = shallowRef(false);
  /** Whether the sidebar is open. */
  const isShown = shallowRef(false);

  function settle(id: string): void {
    isMoving.value = false;
    settled.value = id;
    if (fresh.value !== id) fresh.value = null;
    if (leaving.value.length > 0) remove(leaving.value);
  }

  const shown = computed(() => (isShown.value ? frontSpace.value : null));
  /** The app that can be seen, also when it is the one of the view. */
  const shownApp = computed(() => {
    if (!isShown.value) return null;
    return frontSpace.value?.app ?? (front.value === NOTES ? NOTES : homeOf(area.value).id);
  });
  // A page of the web lies above the window, so it must not show while it moves.
  watch(
    () =>
      shown.value?.app === "web" && !isMoving.value && settled.value === shown.value.id ? shown.value.target : null,
    (id) => (web.besideId = id),
    { immediate: true, flush: "sync" },
  );

  watch([all, fronts, () => drawings.drawings], () => {
    const isLasting = ({ app, target }: Space) => {
      if (app === "terminal") return false; // Its shell ends with the app.
      const chat = app === "chat" && target !== null ? chats.chatOf(target) : null;
      return !chat || (!chat.side && (chat.isSaved || chat.messages.length > 0));
    };
    const spaces = all.value
      .filter((space) => isLasting(space) && !leaving.value.includes(space.id))
      .map((space) =>
        space.app === "draw" && space.target !== null ? { ...space, target: drawings.nextId(space.target) } : space,
      );
    localStorage.setItem(KEY, JSON.stringify({ spaces, fronts: [...fronts] }));
  });

  return {
    area,
    spaces,
    kept,
    front,
    opened,
    fresh,
    problem,
    inCenter,
    open,
    show,
    showAgentBrowser,
    showChanges,
    showApp,
    goBack,
    close,
    moveToCenter,
    titleOf,
    strangerOf,
    markOf,
    place,
    step,
    settled,
    isMoving,
    isShown,
    settle,
    shown,
    shownApp,
  };
});
