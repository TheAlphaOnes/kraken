import { computed, onScopeDispose, readonly, shallowRef, watch } from "vue";
import type { PanelHost } from "../../ui/panel-host";

export type PanelSide = "left" | "right";

/** `share` is that of the window. The right one also holds a terminal, a page or a file. */
export const PANEL_LIMITS: Record<PanelSide, { min: number; max: number; share: number }> = {
  left: { min: 200, max: 420, share: 0.3 },
  right: { min: 200, max: 760, share: 0.5 },
};
const DEFAULT_WIDTH: Record<PanelSide, number> = { left: 260, right: 300 };
/** How long the pointer may be away before a hovered panel closes. */
const LEAVE_DELAY = 200;
/** Of so many chats the width is kept. The one that was changed longest ago goes first. */
const MOST_WIDTHS = 300;

export function clampPanelWidth(side: PanelSide, width: number): number {
  const { min, max } = PANEL_LIMITS[side];
  return Math.round(Math.min(max, Math.max(min, width)));
}

function readSaved(key: string): { open?: unknown; width?: unknown; widths?: unknown } {
  try {
    return JSON.parse(localStorage.getItem(key) ?? "{}") ?? {};
  } catch {
    // A damaged layout preference is not worth an error. Use the defaults.
    return {};
  }
}

/**
 * Open state and width of one side panel, kept between launches. `chat` is the
 * one that has a width of its own. Until the user changes it, it is that of all.
 */
export function useSidePanel(side: PanelSide, chat: () => string | undefined = () => undefined) {
  const key = `kraken.panel.${side}`;
  const saved = readSaved(key);

  const open = shallowRef(typeof saved.open === "boolean" ? saved.open : true);
  const shared = shallowRef(
    Number.isFinite(saved.width) ? clampPanelWidth(side, saved.width as number) : DEFAULT_WIDTH[side],
  );
  const own = shallowRef(
    new Map(
      Object.entries(saved.widths ?? {})
        .filter(([, width]) => Number.isFinite(width))
        .map(([id, width]) => [id, clampPanelWidth(side, width)]),
    ),
  );
  const width = computed(() => own.value.get(chat() ?? "") ?? shared.value);

  function setWidth(next: number) {
    const id = chat();
    if (!id) return void (shared.value = next);
    const others = [...own.value].filter(([other]) => other !== id);
    own.value = new Map([...others, [id, next] as const].slice(-MOST_WIDTHS));
  }

  /** Those that got more room for something once. */
  const widened = new Set<string>();

  /** Once for each chat, and never one whose width the user chose. It never gets narrower. */
  function widen(to: number) {
    const id = chat() ?? "";
    if (own.value.has(id) || widened.has(id) || width.value >= to) return;
    widened.add(id);
    setWidth(clampPanelWidth(side, to));
  }

  // A close that just happened should not be undone by a pointer that is still at the edge.
  let closedAt = 0;
  /** Above the center, because it opened only for a pointer at its edge. Stays so until it has left. */
  const floating = shallowRef(false);
  const docked = computed(() => open.value && !floating.value);
  let isInside = false;
  let holds = 0;
  let leaveTimer: number | undefined;

  function clearLeave() {
    window.clearTimeout(leaveTimer);
    leaveTimer = undefined;
  }

  function close() {
    open.value = false;
    closedAt = Date.now();
  }

  function enter() {
    isInside = true;
    clearLeave();
  }

  function leave() {
    isInside = false;
    if (!open.value || docked.value || holds > 0) return;
    clearLeave();
    leaveTimer = window.setTimeout(close, LEAVE_DELAY);
  }

  // Only the next move tells whether the pointer is over the panel, because a menu could lie above it.
  const lookAgain = () => {
    if (!isInside) leave();
  };

  const host: PanelHost = {
    isOpen: readonly(open),
    hold: () => {
      holds += 1;
      clearLeave();
      return () => {
        holds -= 1;
        if (holds === 0) window.addEventListener("pointermove", lookAgain, { once: true });
      };
    },
  };

  onScopeDispose(() => {
    clearLeave();
    window.removeEventListener("pointermove", lookAgain);
  });

  watch([docked, shared, own], () => {
    const widths = Object.fromEntries(own.value);
    localStorage.setItem(key, JSON.stringify({ open: docked.value, width: shared.value, widths }));
  });

  return {
    open: readonly(open),
    floating: readonly(floating),
    docked,
    width,
    host,
    show: () => {
      if (Date.now() - closedAt < 250) return;
      clearLeave();
      if (!open.value) floating.value = true;
      open.value = true;
    },
    enter,
    leave,
    /** One that floats gets a place of its own. */
    toggle: () => {
      clearLeave();
      if (docked.value) return close();
      floating.value = false;
      open.value = true;
    },
    resize: (next: number) => setWidth(clampPanelWidth(side, next)),
    widen,
    resetWidth: () => setWidth(DEFAULT_WIDTH[side]),
  };
}
