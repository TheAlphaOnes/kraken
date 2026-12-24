export type MediaKind = "picture" | "film" | "sound";

/** `src-tauri/src/project/media.rs` sends only these. */
const ENDINGS: Record<MediaKind, readonly string[]> = {
  picture: ["png", "jpg", "jpeg", "gif", "webp", "avif", "bmp", "ico", "heic", "tif", "tiff"],
  film: ["mp4", "m4v", "mov", "webm", "ogv", "mkv", "avi"],
  sound: ["mp3", "m4a", "aac", "wav", "flac", "ogg", "oga", "opus", "aif", "aiff"],
};
const KINDS = Object.keys(ENDINGS) as MediaKind[];

const endingOf = (path: string) => path.slice(path.lastIndexOf(".") + 1).toLowerCase();

/** What the editor shows instead of text. Null for text. */
export function mediaKind(path: string): MediaKind | null {
  return KINDS.find((kind) => ENDINGS[kind].includes(endingOf(path))) ?? null;
}

/** A picture that is written as text, so it has both. */
export const isDrawnText = (path: string): boolean => endingOf(path) === "svg";
