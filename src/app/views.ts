import {
  Archive,
  ChartBar,
  Code,
  Gear,
  Github,
  Globe,
  Hierarchy,
  PlusMinus,
  RecordCircle3,
  TerminalSquare,
  Puzzle,
  type IconComponent,
} from "reicon-vue";
import { shortcutLabel } from "../lib/platform";

export type ViewId =
  | "agent"
  | "editor"
  | "changes"
  | "graph"
  | "terminal"
  | "web"
  | "github"
  | "usage"
  | "toolbox"
  | "archive"
  | "settings";

interface View {
  id: ViewId;
  label: string;
  icon: IconComponent;
  /** Shown in the tooltip and handled by the shell. */
  shortcut?: string;
}

/** The views of the center space, in the order the bottom bar shows them: ask, plan, review, try, run, edit by hand. */
export const VIEWS: readonly View[] = [
  { id: "agent", label: "Agent", icon: RecordCircle3, shortcut: shortcutLabel("1") },
  { id: "graph", label: "Graph", icon: Hierarchy, shortcut: shortcutLabel("2") },
  { id: "changes", label: "Changes", icon: PlusMinus, shortcut: shortcutLabel("3") },
  { id: "web", label: "Web", icon: Globe, shortcut: shortcutLabel("4") },
  { id: "terminal", label: "Terminal", icon: TerminalSquare, shortcut: shortcutLabel("5") },
  { id: "editor", label: "Editor", icon: Code, shortcut: shortcutLabel("6") },
];

/** These open from the left sidebar, so the bottom bar has no button for them. */
export const GITHUB_VIEW: View = { id: "github", label: "GitHub", icon: Github };
export const USAGE_VIEW: View = { id: "usage", label: "Usage", icon: ChartBar };
export const TOOLBOX_VIEW: View = { id: "toolbox", label: "Toolbox", icon: Puzzle };
export const ARCHIVE_VIEW: View = { id: "archive", label: "Archive", icon: Archive };
export const SETTINGS_VIEW: View = { id: "settings", label: "Settings", icon: Gear };

/** The views that belong to no project. */
export const isOwnView = (view: ViewId) => ["github", "settings", "usage", "toolbox", "archive"].includes(view);

export function viewLabel(id: ViewId): string {
  return (
    [...VIEWS, GITHUB_VIEW, TOOLBOX_VIEW, USAGE_VIEW, ARCHIVE_VIEW, SETTINGS_VIEW].find((view) => view.id === id)
      ?.label ?? ""
  );
}
