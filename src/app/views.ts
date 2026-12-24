import {
  ChartBar,
  Code,
  Gear,
  Hierarchy,
  PlusMinus,
  RecordCircle3,
  TerminalSquare,
  type IconComponent,
} from "reicon-vue";

export type ViewId = "agent" | "editor" | "changes" | "graph" | "terminal" | "usage" | "settings";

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
export const USAGE_VIEW: View = { id: "usage", label: "Usage", icon: ChartBar };
export const SETTINGS_VIEW: View = { id: "settings", label: "Settings", icon: Gear };

export function viewLabel(id: ViewId): string {
  return [...VIEWS, USAGE_VIEW, SETTINGS_VIEW].find((view) => view.id === id)?.label ?? "";
}
