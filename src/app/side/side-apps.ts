import {
  Brush,
  Bug,
  Folder,
  Globe,
  Hierarchy,
  Mobile,
  Note,
  PlayCircle,
  PlusMinus,
  RecordCircle3,
  TerminalSquare,
  Users,
  type IconComponent,
} from "reicon-vue";
import type { ViewId } from "../views";

export type SideAppId =
  | "chat"
  | "files"
  | "changes"
  | "terminal"
  | "web"
  | "draw"
  | "notes"
  | "subagents"
  | "pulls"
  | "issues"
  | "actions"
  | "simulator";

/** What an open app tells with a dot on its icon. */
export type Mark = "needs" | "failed" | "done" | "working";

export const MARK_LABELS: Record<Mark, string> = {
  needs: "Needs you",
  failed: "Could not finish",
  done: "Done",
  working: "Working",
};

export interface SideApp {
  id: SideAppId;
  label: string;
  icon: IconComponent;
  /** The view that shows the same in the center. */
  view?: ViewId;
  /** It always shows the same, so it is there once. */
  isSingle?: boolean;
}

/** What the user can open in the right sidebar, in the order of the menu. */
export const SIDE_APPS: readonly SideApp[] = [
  { id: "chat", label: "Agent", icon: RecordCircle3, view: "agent" },
  { id: "draw", label: "Draw", icon: Brush, view: "graph" },
  { id: "changes", label: "Changes", icon: PlusMinus, view: "changes", isSingle: true },
  { id: "web", label: "Browser", icon: Globe, view: "web" },
  { id: "simulator", label: "Simulator", icon: Mobile, isSingle: true },
  { id: "terminal", label: "Terminal", icon: TerminalSquare, view: "terminal" },
  { id: "files", label: "Files", icon: Folder, view: "editor" },
  { id: "subagents", label: "Subagents", icon: Users, isSingle: true },
  { id: "pulls", label: "Pull requests", icon: Hierarchy },
  { id: "issues", label: "Issues", icon: Bug },
  { id: "actions", label: "Actions", icon: PlayCircle },
];

/** Beside every view by itself, so the user never opens it. */
export const SCRATCHPAD: SideApp = { id: "notes", label: "Scratchpad", icon: Note, isSingle: true };

export const sideApp = (id: SideAppId): SideApp => SIDE_APPS.find((app) => app.id === id)!;

/** What comes first beside each view: its own list, or the scratchpad when it has none. */
export const homeOf = (view: ViewId): SideApp =>
  SIDE_APPS.find((app) => app.view === view && app.id !== "chat") ?? SCRATCHPAD;
