import { defineStore } from "pinia";
import { shallowRef, watch } from "vue";

const ORDER_KEY = "kraken.session-order";
const PROJECT_KEY = "kraken.session-project";

function savedOrder(): string[] {
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(ORDER_KEY) ?? "[]");
    return Array.isArray(saved) ? saved.filter((id) => typeof id === "string") : [];
  } catch {
    return []; // Damaged, so the sessions are sorted by time again.
  }
}

/** What the left sidebar shows, shared by the list and its footer. */
export const useSidebarStore = defineStore("sidebar", () => {
  /** The list shows the archived sessions instead of the active ones. */
  const showArchived = shallowRef(false);

  /** The id of the open chat, while the user chooses where it moves. */
  const moving = shallowRef<string | null>(null);

  /** Only the sessions of this project are listed. Null lists all. */
  const project = shallowRef(localStorage.getItem(PROJECT_KEY));
  watch(project, (project) => {
    if (project) localStorage.setItem(PROJECT_KEY, project);
    else localStorage.removeItem(PROJECT_KEY);
  });

  /** The ids of the sessions as the user put them. Empty until they move one. */
  const order = shallowRef(savedOrder());
  watch(order, (order) => localStorage.setItem(ORDER_KEY, JSON.stringify(order)));

  /** Sessions that the user did not place yet, such as a new one, stay first and as they came. */
  function arrange<T extends { id: string }>(sessions: T[], places = order.value): T[] {
    if (places.length === 0) return sessions;
    const placeOf = new Map(places.map((id, place) => [id, place]));
    return [...sessions].sort((a, b) => (placeOf.get(a.id) ?? -1) - (placeOf.get(b.id) ?? -1));
  }

  /** Puts a session before or after another one. `shown` has all sessions as they stand now. */
  function place(shown: string[], id: string, side: "before" | "after", other: string): void {
    const known = new Set(order.value);
    // Those that are not shown, such as archived ones, keep their place too.
    const next = [...shown.filter((session) => !known.has(session)), ...order.value].filter(
      (session) => session !== id,
    );
    next.splice(next.indexOf(other) + (side === "after" ? 1 : 0), 0, id);
    order.value = next;
  }

  function sortByTime(): void {
    order.value = [];
  }

  return { showArchived, moving, project, order, arrange, place, sortByTime };
});
