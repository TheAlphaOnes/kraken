import { defineStore } from "pinia";
import { computed, shallowReactive, shallowRef, watch } from "vue";
import type { ViewId } from "../views";
import { SIDE_APPS, defaultApp, isSideApp, type SideAppId } from "./side-apps";

const KEY = "kraken.side-apps";

function readChosen(): [ViewId, SideAppId][] {
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(KEY) ?? "[]");
    return Array.isArray(saved) ? saved.filter((pair) => Array.isArray(pair) && isSideApp(pair[1])) : [];
  } catch {
    return []; // Damaged, so each view begins with its own app again.
  }
}

/** Which app the right sidebar shows, and how far it is opened there. */
export const useSideAppsStore = defineStore("side-apps", () => {
  /** The view in the center. One without a right sidebar does not count. */
  const area = shallowRef<ViewId>("agent");
  /** Each view remembers the app that the user chose beside it. */
  const chosen = shallowReactive(new Map(readChosen()));
  watch(chosen, () => localStorage.setItem(KEY, JSON.stringify([...chosen])));

  const app = computed({
    get: () => chosen.get(area.value) ?? defaultApp(area.value),
    set: (id) => void chosen.set(area.value, id),
  });

  /** The apps that show one thing, such as a file, and not their list. */
  const opened = shallowReactive(new Set<SideAppId>(["terminal", "web"]));
  /** What the center shows already is not shown twice. */
  const isInCenter = (id: SideAppId) => SIDE_APPS.find((app) => app.id === id)?.view === area.value;
  const showsOne = (id: SideAppId) => opened.has(id) && !isInCenter(id);

  /** The app that stands still. A terminal, a page and a drawing are there only then. */
  const settled = shallowRef<SideAppId | null>(null);
  const isMoving = shallowRef(false);
  /** Whether the sidebar is open. */
  const isShown = shallowRef(false);
  /** A page of the web lies above the window, so it must not show while it moves. */
  const showsWeb = computed(() => isShown.value && !isMoving.value && settled.value === "web" && showsOne("web"));

  function step(by: number): void {
    const next = SIDE_APPS[SIDE_APPS.findIndex(({ id }) => id === app.value) + by];
    if (next) app.value = next.id;
  }

  return { area, app, opened, isInCenter, showsOne, settled, isMoving, isShown, showsWeb, step };
});
