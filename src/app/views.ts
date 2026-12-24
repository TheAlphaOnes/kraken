import {
  ChartBar,
  Code,
  Gear,
  Hierarchy,
  Inbox,
  PlusMinus,
  RecordCircle3,
  TerminalSquare,
  Puzzle,
  type IconComponent,
} from "reicon-vue";

export type ViewId = "agent" | "editor" | "changes" | "graph" | "terminal" | "inbox" | "usage" | "toolbox" | "settings";

interface View {
  id: ViewId;
  label: string;
  icon: IconComponent;
}

/** The views of the center space, in the order the bottom bar shows them. */
export const VIEWS: readonly View[] = [
  { id: "agent", label: "Agent", icon: RecordCircle3 },
  { id: "editor", label: "Editor", icon: Code },
  { id: "changes", label: "Changes", icon: PlusMinus },
  { id: "graph", label: "Graph", icon: Hierarchy },
  { id: "terminal", label: "Terminal", icon: TerminalSquare },
];

/** These open from the left sidebar, so the bottom bar has no button for them. */
export const INBOX_VIEW: View = { id: "inbox", label: "Needs you", icon: Inbox };
export const USAGE_VIEW: View = { id: "usage", label: "Usage", icon: ChartBar };
export const TOOLBOX_VIEW: View = { id: "toolbox", label: "Toolbox", icon: Puzzle };
export const SETTINGS_VIEW: View = { id: "settings", label: "Settings", icon: Gear };

/** The views that belong to no project. */
export const isOwnView = (view: ViewId) => ["inbox", "settings", "usage", "toolbox"].includes(view);

export function viewLabel(id: ViewId): string {
  return [...VIEWS, INBOX_VIEW, TOOLBOX_VIEW, USAGE_VIEW, SETTINGS_VIEW].find((view) => view.id === id)?.label ?? "";
}
