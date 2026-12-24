import { onScopeDispose, readonly, shallowRef, watch } from "vue";

export type PanelSide = "left" | "right";

export const PANEL_LIMITS = { min: 200, max: 420 } as const;
const DEFAULT_WIDTH: Record<PanelSide, number> = { left: 260, right: 300 };
/** How long the pointer may be away before a hovered panel closes. */
const LEAVE_DELAY = 200;

export function clampPanelWidth(width: number): number {
  return Math.round(Math.min(PANEL_LIMITS.max, Math.max(PANEL_LIMITS.min, width)));
}

function readSaved(key: string): { open?: unknown; width?: unknown } {
  try {
    return JSON.parse(localStorage.getItem(key) ?? "{}") ?? {};
  } catch {
    // A damaged layout preference is not worth an error. Use the defaults.
    return {};
  }
}

/** Open state and width of one side panel, kept between launches. */
export function useSidePanel(side: PanelSide) {
  const key = `kraken.panel.${side}`;
  const saved = readSaved(key);

  const open = shallowRef(typeof saved.open === "boolean" ? saved.open : true);
  const width = shallowRef(
    Number.isFinite(saved.width) ? clampPanelWidth(saved.width as number) : DEFAULT_WIDTH[side],
  );

  // A close that just happened should not be undone by a pointer that is still at the edge.
  let closedAt = 0;
  // Whether the panel is open only because the pointer reached its edge.
  let hovered = false;
  let leaveTimer: number | undefined;

  function clearLeave() {
    window.clearTimeout(leaveTimer);
    leaveTimer = undefined;
  }

  function close() {
    open.value = false;
    hovered = false;
    closedAt = Date.now();
  }

  onScopeDispose(clearLeave);

  watch([open, width], () => {
    localStorage.setItem(key, JSON.stringify({ open: open.value, width: width.value }));
  });

  return {
    open: readonly(open),
    width: readonly(width),
    show: () => {
      if (Date.now() - closedAt < 250) return;
      clearLeave();
      if (!open.value) hovered = true;
      open.value = true;
    },
    enter: clearLeave,
    leave: () => {
      if (!hovered || !open.value) return;
      clearLeave();
      leaveTimer = window.setTimeout(close, LEAVE_DELAY);
    },
    toggle: () => {
      clearLeave();
      hovered = false;
      open.value = !open.value;
      if (!open.value) closedAt = Date.now();
    },
    resize: (next: number) => {
      width.value = clampPanelWidth(next);
    },
    resetWidth: () => {
      width.value = DEFAULT_WIDTH[side];
    },
  };
}
