import {
  Brush,
  Folder,
  Github,
  Globe,
  Note,
  PlusMinus,
  TerminalSquare,
  Users,
  type IconComponent,
} from "reicon-vue";
import type { ViewId } from "../views";

export type SideAppId = "notes" | "files" | "changes" | "terminal" | "web" | "draw" | "agents" | "github";

export interface SideApp {
  id: SideAppId;
  label: string;
  icon: IconComponent;
  /** The view that has the same in the center. Beside it, the app is only its list. */
  view?: ViewId;
}

/** The apps of the right sidebar, in the order of the dots. */
export const SIDE_APPS: readonly SideApp[] = [
  { id: "notes", label: "Scratchpad", icon: Note },
  { id: "files", label: "Files", icon: Folder, view: "editor" },
  { id: "changes", label: "Changes", icon: PlusMinus, view: "changes" },
  { id: "terminal", label: "Terminal", icon: TerminalSquare, view: "terminal" },
  { id: "web", label: "Browser", icon: Globe, view: "web" },
  { id: "draw", label: "Draw", icon: Brush, view: "graph" },
  { id: "agents", label: "Agents", icon: Users },
  { id: "github", label: "GitHub", icon: Github },
];

/** What each view begins with: its own list, and the notes beside a chat. */
export const defaultApp = (view: ViewId): SideAppId => SIDE_APPS.find((app) => app.view === view)?.id ?? "notes";

export const isSideApp = (id: unknown): id is SideAppId => SIDE_APPS.some((app) => app.id === id);
