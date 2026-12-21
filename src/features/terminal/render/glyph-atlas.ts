import { drawBoxGlyph } from "./box-glyphs";
import type { GlyphEntry } from "./frame";

export interface CellMetrics {
  /** Device pixels. */
  width: number;
  height: number;
  baseline: number;
}

export interface TerminalFont {
  family: string;
  /** Device pixels. */
  size: number;
}

const LAYER_SIZE = 2048;
const MAX_LAYERS = 8;
const SLOT_COLUMNS = 1024;
const SLOT_ROWS = 64;
const LINE_HEIGHT = 1.2;

interface Slot {
  x: number;
  y: number;
  layer: number;
  isColor: boolean;
}

/** Draws each glyph once and keeps it in a texture on the graphics card. */
export class GlyphAtlas {
  readonly padding: { x: number; y: number };
  readonly texture: WebGLTexture;
  readonly slotTexture: WebGLTexture;

  private readonly slots = new Map<string, Slot>();
  private readonly narrow: OffscreenCanvasRenderingContext2D;
  private readonly wide: OffscreenCanvasRenderingContext2D;
  private next = { x: 0, y: 0, layer: 0 };

  constructor(
    private readonly gl: WebGL2RenderingContext,
    private readonly font: TerminalFont,
    private readonly cell: CellMetrics,
    private readonly layers = 1,
  ) {
    // Room for accents, italics and wide symbols that leave their cell.
    this.padding = { x: Math.ceil(cell.width / 4), y: Math.ceil(cell.height / 8) };
    this.narrow = this.createContext(1);
    this.wide = this.createContext(2);

    this.texture = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D_ARRAY, this.texture);
    gl.texStorage3D(gl.TEXTURE_2D_ARRAY, 1, gl.RGBA8, LAYER_SIZE, LAYER_SIZE, layers);
    gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_MAG_FILTER, gl.NEAREST);

    this.slotTexture = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, this.slotTexture);
    gl.texStorage2D(gl.TEXTURE_2D, 1, gl.RGBA16UI, SLOT_COLUMNS, SLOT_ROWS);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
  }

  /** Returns false when the atlas is full. The caller then builds a larger one. */
  add(glyph: GlyphEntry): boolean {
    const key = `${Number(glyph.bold)}${Number(glyph.italic)}${Number(glyph.wide)}${glyph.text}`;
    let slot = this.slots.get(key);
    if (!slot) {
      slot = this.draw(glyph);
      if (!slot) return false;
      this.slots.set(key, slot);
    }
    const { gl } = this;
    gl.bindTexture(gl.TEXTURE_2D, this.slotTexture);
    gl.texSubImage2D(
      gl.TEXTURE_2D, 0, glyph.id % SLOT_COLUMNS, Math.floor(glyph.id / SLOT_COLUMNS), 1, 1,
      gl.RGBA_INTEGER, gl.UNSIGNED_SHORT,
      new Uint16Array([slot.x, slot.y, slot.layer, Number(slot.isColor)]),
    );
    return true;
  }

  /** An empty atlas with twice the room. */
  grown(): GlyphAtlas {
    const layers = Math.min(this.layers * 2, MAX_LAYERS);
    this.dispose();
    return new GlyphAtlas(this.gl, this.font, this.cell, layers);
  }

  get canGrow(): boolean {
    return this.layers < MAX_LAYERS;
  }

  dispose(): void {
    this.gl.deleteTexture(this.texture);
    this.gl.deleteTexture(this.slotTexture);
  }

  private createContext(cells: number): OffscreenCanvasRenderingContext2D {
    const canvas = new OffscreenCanvas(
      this.cell.width * cells + this.padding.x * 2,
      this.cell.height + this.padding.y * 2,
    );
    return get2d(canvas);
  }

  private draw(glyph: GlyphEntry): Slot | undefined {
    const context = glyph.wide ? this.wide : this.narrow;
    const { width, height } = context.canvas;
    const { next } = this;
    if (next.x + width > LAYER_SIZE) {
      next.x = 0;
      next.y += height;
    }
    if (next.y + height > LAYER_SIZE) {
      next.x = 0;
      next.y = 0;
      next.layer++;
    }
    if (next.layer >= this.layers) return undefined;

    context.resetTransform();
    context.clearRect(0, 0, width, height);
    context.fillStyle = "#fff";
    context.strokeStyle = "#fff";
    context.translate(this.padding.x, this.padding.y);
    const cellsWidth = width - this.padding.x * 2;
    if (!drawBoxGlyph(context, glyph.text, cellsWidth, this.cell.height)) {
      this.drawText(context, glyph, cellsWidth);
    }

    const image = context.getImageData(0, 0, width, height);
    const isColor = hasColor(image.data);
    const { gl } = this;
    gl.bindTexture(gl.TEXTURE_2D_ARRAY, this.texture);
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
    gl.texSubImage3D(
      gl.TEXTURE_2D_ARRAY, 0, next.x, next.y, next.layer, width, height, 1,
      gl.RGBA, gl.UNSIGNED_BYTE, image,
    );
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false);

    const slot = { x: next.x, y: next.y, layer: next.layer, isColor };
    next.x += width;
    return slot;
  }

  private drawText(context: OffscreenCanvasRenderingContext2D, glyph: GlyphEntry, width: number) {
    context.font = fontString(this.font, glyph.bold, glyph.italic);
    context.textBaseline = "alphabetic";
    if (glyph.text.length === 1 && glyph.text < "\u0250") {
      context.fillText(glyph.text, 0, this.cell.baseline);
      return;
    }
    // Fallback fonts and icons have their own widths. Center them, and shrink
    // the ones that would run into the next cell.
    const advance = context.measureText(glyph.text).width;
    const scale = Math.min(1, width / advance);
    const middle = this.cell.height / 2;
    context.translate((width - advance * scale) / 2, middle);
    context.scale(scale, scale);
    context.fillText(glyph.text, 0, this.cell.baseline - middle);
  }
}

export function measureCell(font: TerminalFont): CellMetrics {
  const context = get2d(new OffscreenCanvas(1, 1));
  context.font = fontString(font, false, false);
  const { width, fontBoundingBoxAscent: ascent, fontBoundingBoxDescent: descent } =
    context.measureText("M");
  const height = Math.round(font.size * LINE_HEIGHT);
  return {
    width: Math.max(1, Math.round(width)),
    height,
    baseline: Math.round((height - ascent - descent) / 2 + ascent),
  };
}

function fontString(font: TerminalFont, bold: boolean, italic: boolean): string {
  return `${italic ? "italic " : ""}${bold ? 700 : 400} ${font.size}px ${font.family}`;
}

function get2d(canvas: OffscreenCanvas): OffscreenCanvasRenderingContext2D {
  const context = canvas.getContext("2d", { willReadFrequently: true });
  if (!context) throw new Error("This system cannot draw text to a canvas.");
  return context;
}

/** Text is drawn in white, so any other color means an emoji. */
function hasColor(pixels: Uint8ClampedArray): boolean {
  for (let i = 0; i < pixels.length; i += 4) {
    if (pixels[i + 3] > 32 && Math.min(pixels[i], pixels[i + 1], pixels[i + 2]) < 200) return true;
  }
  return false;
}
