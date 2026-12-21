import {
  Code,
  Gear,
  Hierarchy,
  RecordCircle3,
  TerminalSquare,
  type IconComponent,
} from "reicon-vue";

export type ViewId = "agent" | "editor" | "graph" | "terminal" | "settings";

interface View {
  id: ViewId;
  label: string;
  icon: IconComponent;
}

/** The views of the center space, in the order the bottom bar shows them. */
export const VIEWS: readonly View[] = [
  { id: "agent", label: "Agent", icon: RecordCircle3 },
  { id: "editor", label: "Editor", icon: Code },
  { id: "graph", label: "Graph", icon: Hierarchy },
  { id: "terminal", label: "Terminal", icon: TerminalSquare },
];

/** Opens from the left sidebar, so the bottom bar has no button for it. */
export const SETTINGS_VIEW: View = { id: "settings", label: "Settings", icon: Gear };

export function viewLabel(id: ViewId): string {
  return [...VIEWS, SETTINGS_VIEW].find((view) => view.id === id)?.label ?? "";
}
