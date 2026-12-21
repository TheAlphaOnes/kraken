/** Reads the binary frames that `src-tauri/src/terminal/frame.rs` writes. */

export const CELL_WORDS = 4;
const PLACEMENT_WORDS = 11;

export interface FrameHeader {
  cols: number;
  rows: number;
  cursor: { x: number; y: number; shape: CursorShape; blinks: boolean };
  mouseTracking: boolean;
  /** The program follows the pointer even when no button is down. */
  mouseMotion: boolean;
  fullScreen: boolean;
  wantsKeyRelease: boolean;
  background: number;
  cursorColor: number;
  scroll: { total: number; offset: number; visible: number };
}

export type CursorShape = "bar" | "block" | "underline" | "hollow" | "hidden";
const CURSOR_SHAPES: readonly CursorShape[] = ["bar", "block", "underline", "hollow"];

export interface GlyphEntry {
  id: number;
  text: string;
  bold: boolean;
  italic: boolean;
  wide: boolean;
}

export interface Placement {
  image: string;
  x: number;
  y: number;
  width: number;
  height: number;
  source: { x: number; y: number; width: number; height: number };
  z: number;
}

export interface ImageData32 {
  key: string;
  width: number;
  height: number;
  pixels: Uint8Array;
}

export interface Frame {
  /** The sender forgot every earlier glyph and image. */
  restart: boolean;
  header: FrameHeader;
  glyphs: GlyphEntry[];
  rows: { y: number; cells: Uint32Array }[];
  images: { placements: Placement[]; uploads: ImageData32[] } | null;
}

const decoder = new TextDecoder();

export function decodeFrame(buffer: ArrayBuffer): Frame {
  const words = new Uint32Array(buffer);
  let at = 0;
  const next = () => words[at++];
  const nextSigned = () => next() | 0;

  const restart = next() === 1;
  const [cols, rows, x, y, shape, blinks, modes, , background, cursorColor, total, offset, visible] =
    words.subarray(at, at + 13);
  at += 13;
  const glyphCount = next();
  const rowCount = next();
  const hasImages = next() === 1;

  const glyphs: GlyphEntry[] = [];
  for (let i = 0; i < glyphCount; i++) {
    const id = next();
    const style = next();
    const length = next();
    const text = decoder.decode(new Uint8Array(buffer, at * 4, length));
    at += Math.ceil(length / 4);
    glyphs.push({
      id,
      text,
      bold: (style & 1) !== 0,
      italic: (style & 2) !== 0,
      wide: (style & 4) !== 0,
    });
  }

  const changed: Frame["rows"] = [];
  for (let i = 0; i < rowCount; i++) {
    const row = next();
    changed.push({ y: row, cells: words.subarray(at, at + cols * CELL_WORDS) });
    at += cols * CELL_WORDS;
  }

  let images: Frame["images"] = null;
  if (hasImages) {
    const placements: Placement[] = [];
    const placementCount = next();
    for (let i = 0; i < placementCount; i++) {
      const end = at + PLACEMENT_WORDS;
      placements.push({
        image: `${next()}:${next()}`,
        x: nextSigned(),
        y: nextSigned(),
        width: next(),
        height: next(),
        source: { x: next(), y: next(), width: next(), height: next() },
        z: nextSigned(),
      });
      at = end;
    }
    const uploads: ImageData32[] = [];
    const uploadCount = next();
    for (let i = 0; i < uploadCount; i++) {
      const key = `${next()}:${next()}`;
      const width = next();
      const height = next();
      uploads.push({ key, width, height, pixels: new Uint8Array(buffer, at * 4, width * height * 4) });
      at += width * height;
    }
    images = { placements, uploads };
  }

  return {
    restart,
    header: {
      cols,
      rows,
      cursor: { x, y, shape: CURSOR_SHAPES[shape] ?? "hidden", blinks: blinks === 1 },
      mouseTracking: (modes & 1) !== 0,
      mouseMotion: (modes & 2) !== 0,
      fullScreen: (modes & 4) !== 0,
      wantsKeyRelease: (modes & 8) !== 0,
      background,
      cursorColor,
      scroll: { total, offset, visible },
    },
    glyphs,
    rows: changed,
    images,
  };
}
