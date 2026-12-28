import { watch, type Ref } from "vue";
import { useChatsStore, type Chat } from "../features/chat/chats-store";
import type { DrawingWish } from "../features/diagrams/agent-drawing";
import { useDrawingsStore } from "../features/diagrams/drawings-store";
import { useOpenFilesStore } from "../features/editor/open-files-store";
import { useProjectStore } from "../features/project/project-store";
import { terminalApi } from "../features/terminal/api";
import { useTerminalsStore } from "../features/terminal/terminals-store";
import { useWebStore } from "../features/web/web-store";
import { useSpacesStore } from "./side/spaces-store";
import type { ViewId } from "./views";

/** Of the end of a terminal. An agent pays for each word. */
const MOST_LINES = 200;
const LOCAL = ["localhost", "127.0.0.1", "[::1]"];

type Input = Record<string, unknown>;

const wordOf = (input: Input, key: string) => {
  const value = input[key];
  return typeof value === "string" && value.trim() ? value.trim() : undefined;
};

/**
 * The tools of the app for the agents. Keep in step with `src-tauri/src/agents/app_tools.rs`, which describes them.
 * They ask the user nothing, so none may do more than draw, show and add notes. Commands that the app runs for an
 * agent ask by themselves and never come here, see `app_tasks.rs`.
 */
export function setUpAgentTools(activeView: Ref<ViewId>): void {
  const chats = useChatsStore();
  const drawings = useDrawingsStore();
  const spaces = useSpacesStore();
  const files = useOpenFilesStore();
  const terminals = useTerminalsStore();
  const web = useWebStore();
  const projects = useProjectStore();

  /** The terminals that each chat opened. It must not read those of the user. */
  const own = new Map<number, string>();

  /** Beside what the user looks at. In another project, it would show nothing that belongs there. */
  const canShow = (chat: Chat) => chat.project === projects.openPath;

  /** The drawing that an agent showed beside the chat last. It fills the center as soon as the user goes to the drawings. */
  let shownDrawing: string | null = null;
  watch(activeView, (view) => {
    if (view !== "graph" || !shownDrawing) return;
    const drawing = drawings.drawingOf(shownDrawing);
    if (drawing?.project !== projects.openPath) return;
    if (drawings.aside.has(shownDrawing)) drawings.open(shownDrawing);
    shownDrawing = null;
  });

  async function showDrawing(chat: Chat, name: string): Promise<void> {
    await drawings.load();
    const drawing = drawings.drawings.find((drawing) => drawing.name === name);
    if (!drawing || (activeView.value === "graph" && drawings.active?.id === drawing.id)) return;
    if (!canShow(chat)) return;
    await spaces.show(
      "draw",
      () => drawings.setAside(drawing.id),
      () => drawing.id,
    );
    if (activeView.value !== "graph") shownDrawing = drawing.id;
  }

  async function draw(chat: Chat, { name: _, ...wish }: Input, name: string): Promise<string> {
    // Loaded on first use, because few chats draw.
    const { changeDrawing, loadFont, outline } = await import("../features/diagrams/agent-drawing");
    await loadFont();
    const made = await drawings.rewrite(chat.project, name, (elements) => changeDrawing(elements, wish as DrawingWish));
    await showDrawing(chat, made.name);
    return `“${made.name}” is drawn, in .kraken/drawings/${made.name}.opendraw. It has:\n${outline(made.elements)}`;
  }

  async function read(chat: Chat, wanted?: string): Promise<string> {
    if (!wanted) {
      const names = await drawings.names(chat.project);
      return names.length > 0 ? names.map((name) => `- ${name}`).join("\n") : "This project has no drawings yet.";
    }
    const { outline, tieLooseArrows } = await import("../features/diagrams/agent-drawing");
    return outline(tieLooseArrows(await drawings.elementsOf(chat.project, wanted)));
  }

  async function show(chat: Chat, input: Input): Promise<string> {
    const [file, drawing, page] = ["file", "drawing", "page"].map((key) => wordOf(input, key));
    if ([file, drawing, page, input.changes === true || undefined].filter(Boolean).length !== 1)
      throw new Error("Give exactly one of file, drawing, page and changes.");
    if (!canShow(chat)) throw new Error("The user looks at another project now. Tell them in the chat instead.");
    if (drawing) {
      const known = await drawings.find(chat.project, drawing);
      if (!known) throw new Error(`There is no drawing “${drawing}”.`);
      await showDrawing(chat, known.name);
      return "The user sees it.";
    }
    if (page) {
      const url = URL.canParse(page) ? new URL(page) : null;
      if (!url || !["http:", "https:"].includes(url.protocol) || !LOCAL.includes(url.hostname) || url.username)
        throw new Error(
          "Only pages of this computer can be shown, such as http://localhost:3000. Give the user a link instead.",
        );
      const known = web.besidePages.find((other) => other.url === url.href && !other.agent);
      let id = known?.id ?? "";
      await spaces.show(
        "web",
        () => (known ? web.step(id, "reload") : (id = web.create(url.href, true) ?? "")),
        () => id,
      );
      return "The page opens beside the chat.";
    }
    const root = chat.worktree ?? chat.project;
    if (root !== projects.folder)
      throw new Error("The user looks at another worktree now. Tell them in the chat instead.");
    if (!file) {
      if (activeView.value !== "changes") await spaces.showChanges();
      return "The user sees the changes.";
    }
    const path = (file.startsWith(`${root}/`) ? file.slice(root.length + 1) : file).replace(/^\.\//, "");
    const line = Number(input.line);
    const place = Number.isInteger(line) && line > 0 ? { line, column: 0, length: 0 } : undefined;
    // In the editor it is in front already.
    if (activeView.value === "editor" && files.activePath === path) await files.open(path, place);
    else
      await spaces.show(
        "files",
        () => files.openAside(path, place),
        () => `${root}/${path}`,
      );
    if (!files.fileOf(path)) throw new Error(files.error ?? `“${path}” could not be opened.`);
    return "The user sees it.";
  }

  async function openTerminal(chat: Chat, command: string): Promise<string> {
    if ((chat.worktree ?? chat.project) !== projects.folder)
      throw new Error("The user looks at another project now. Give them the command in the chat.");
    let id = 0;
    await spaces.show(
      "terminal",
      async () => (id = await terminals.openAside()),
      () => String(id),
    );
    own.set(id, chat.id);
    await terminalApi.input(id, { type: "text", text: command });
    return `Terminal ${id} has the command. It runs when the user presses Enter.`;
  }

  async function readTerminal(chat: Chat, id: number): Promise<string> {
    if (own.get(id) !== chat.id) throw new Error("You can read only the terminals that you opened in this chat.");
    if (!terminals.tabOf(id)) throw new Error("The user closed this terminal.");
    const lines = (await terminalApi.text(id)).trimEnd().split("\n");
    return `${lines.slice(-MOST_LINES).join("\n") || "It is empty."}\n\n${(await terminalApi.isBusy(id)) ? "A command runs in it." : "No command runs in it."}`;
  }

  chats.appTools = async (chat, tool, input) => {
    const name = wordOf(input, "name");
    if (tool === "app_draw") {
      if (!name) throw new Error("The drawing needs a name.");
      return draw(chat, input, name);
    }
    if (tool === "app_read_drawing") return read(chat, name);
    if (tool === "app_read_notes") {
      const { readNotes } = await import("../features/scratchpad/notes");
      return (await readNotes(chat.project)) || "The scratchpad is empty.";
    }
    if (tool === "app_add_notes") {
      const text = wordOf(input, "text");
      if (!text) throw new Error("There is nothing to add.");
      const { addNotes } = await import("../features/scratchpad/notes");
      await addNotes(chat.project, text);
      return "It stands at the end of the scratchpad.";
    }
    if (tool === "app_show") return show(chat, input);
    if (tool === "app_open_terminal") return openTerminal(chat, wordOf(input, "command") ?? "");
    if (tool === "app_read_terminal") return readTerminal(chat, Number(input.terminal));
    throw new Error(`There is no tool “${tool}”.`);
  };
}
