import { parsePersistedScene, renderThumbnail, type PersistedScene } from "@opendrawjs/editor";

export type DrawingFile = PersistedScene["file"];
type Elements = DrawingFile["elements"];

/** OpenDraw's own background. In a file it means that the drawing follows the theme. */
export const STOCK_BACKGROUND = "#121212";

/** One line per change in Git, and easy to read for an agent. */
export function drawingText(elements: readonly Elements[number][], viewBackgroundColor: string): string {
  return JSON.stringify({ type: "opendraw", version: 1, elements, appState: { viewBackgroundColor } }, null, 2);
}

/** Throws when it is not a drawing. Elements that are damaged are left out. */
export function parseDrawing(text: string): DrawingFile {
  const scene = parsePersistedScene({ type: "opendraw-scene", version: 1, file: JSON.parse(text) });
  if (!scene) throw new Error("This is not a drawing.");
  return scene.file;
}

export function previewOf(text: string): string | null {
  const { elements, appState } = parseDrawing(text);
  const { viewBackgroundColor: color } = appState;
  return renderThumbnail({
    elements,
    viewBackgroundColor: color === STOCK_BACKGROUND ? "transparent" : color,
    theme: "dark",
  });
}

/** What OpenDraw kept in the browser storage, before drawings were files. */
export function oldDrawings(): { name: string; text: string }[] {
  try {
    const { files = [] } = JSON.parse(localStorage.getItem("kraken.diagrams") ?? "{}") as {
      files?: { name: string; storageKey: string }[];
    };
    return files.flatMap(({ name, storageKey }) => {
      const scene = parsePersistedScene(JSON.parse(localStorage.getItem(storageKey) ?? "null"));
      if (!scene || scene.file.elements.length === 0) return [];
      const { elements, appState } = scene.file;
      const fileName = name.replace(/[/\\:]/g, "-").replace(/^\.+/, "") || "Untitled";
      return [{ name: fileName, text: drawingText(elements, appState.viewBackgroundColor) }];
    });
  } catch (reason) {
    console.error("Could not read the drawings from before.", reason);
    return [];
  }
}
