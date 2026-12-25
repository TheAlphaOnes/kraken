import {
  CELL_WORDS,
  type CursorShape,
  type Frame,
  type FrameHeader,
  type GlyphEntry,
  type ImageData32,
  type Placement,
} from "./frame";
import { GlyphAtlas, measureCell, type CellMetrics, type TerminalFont } from "./glyph-atlas";
import {
  GLYPH_FRAGMENT,
  GLYPH_VERTEX,
  GRID_FRAGMENT,
  GRID_VERTEX,
  IMAGE_FRAGMENT,
  IMAGE_VERTEX,
} from "./shaders";

export interface LinkRange {
  row: number;
  start: number;
  end: number;
}

export interface DrawState {
  cursorShape: CursorShape;
  /** False in the dark half of a blink. */
  blinkVisible: boolean;
  link: LinkRange | null;
}

const SHAPE_CODES: Record<CursorShape, number> = { bar: 0, block: 1, underline: 2, hollow: 3, hidden: -1 };
const WIDE = 1 << 20;
/** Images this far back go behind the cell backgrounds (Kitty's rule). */
const BEHIND_BACKGROUND = -(2 ** 30);

type Rgba = [number, number, number, number];

/**
 * Draws the grid with WebGL2. The cells live in a texture, so a frame uploads
 * only the rows that changed and needs three draw calls at any size.
 */
export class TerminalRenderer {
  cell: CellMetrics = { width: 1, height: 1, baseline: 1 };

  private readonly gl: WebGL2RenderingContext;
  private readonly grid: Program;
  private readonly glyph: Program;
  private readonly image: Program;
  private atlas: GlyphAtlas | null = null;
  private readonly glyphs = new Map<number, GlyphEntry>();
  private cells: { texture: WebGLTexture; cols: number; rows: number } | null = null;
  private readonly images = new Map<string, { texture: WebGLTexture; width: number; height: number }>();
  private placements: Placement[] = [];
  private header: FrameHeader | null = null;
  private cursorWidth = 1;
  private shownRows = new Map<number, Uint32Array>();

  constructor(
    private readonly canvas: HTMLCanvasElement,
    private readonly selection: Rgba,
    /** What is behind the terminal shows through, in place of the color of its background. */
    private readonly isClear = false,
  ) {
    const gl = canvas.getContext("webgl2", {
      alpha: isClear,
      antialias: false,
      depth: false,
      powerPreference: "high-performance",
    });
    if (!gl) throw new Error("The terminal needs WebGL2, which is not available on this system.");
    this.gl = gl;
    this.grid = new Program(gl, GRID_VERTEX, GRID_FRAGMENT);
    this.glyph = new Program(gl, GLYPH_VERTEX, GLYPH_FRAGMENT);
    this.image = new Program(gl, IMAGE_VERTEX, IMAGE_FRAGMENT);
    gl.bindVertexArray(gl.createVertexArray());
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
  }

  setFont(font: TerminalFont): void {
    this.cell = measureCell(font);
    this.atlas?.dispose();
    this.atlas = new GlyphAtlas(this.gl, font, this.cell);
    this.addGlyphs(this.glyphs.values());
  }

  apply(frame: Frame): void {
    if (frame.restart) {
      this.glyphs.clear();
      this.placements = [];
      this.dropImages(() => true);
    }
    for (const glyph of frame.glyphs) this.glyphs.set(glyph.id, glyph);
    this.addGlyphs(frame.glyphs);
    this.uploadRows(frame);
    if (frame.images) this.setImages(frame.images.placements, frame.images.uploads);
    this.header = frame.header;

    const { x, y } = frame.header.cursor;
    const row = this.shownRows.get(y);
    this.cursorWidth = row && (row[x * CELL_WORDS] & WIDE) !== 0 ? 2 : 1;
  }

  draw(state: DrawState): void {
    const { gl, header, atlas, cells, cell, canvas } = this;
    if (!header || !atlas || !cells) return;

    const width = header.cols * cell.width;
    const height = header.rows * cell.height;
    if (canvas.width !== width || canvas.height !== height) {
      canvas.width = width;
      canvas.height = height;
    }
    gl.viewport(0, 0, width, height);
    const background = unpack(header.background);
    if (this.isClear) gl.clearColor(0, 0, 0, 0);
    else gl.clearColor(...background);
    gl.clear(gl.COLOR_BUFFER_BIT);

    const cursor = [header.cursor.x, header.cursor.y, this.cursorWidth, SHAPE_CODES[state.cursorShape]];
    this.drawImages(width, height, (z) => z < BEHIND_BACKGROUND);

    const { grid, glyph } = this;
    grid.use();
    this.bindCells(grid);
    gl.uniform2i(grid.at("uCell"), cell.width, cell.height);
    gl.uniform1i(grid.at("uHeight"), height);
    gl.uniform1i(grid.at("uBaseline"), cell.baseline);
    gl.uniform1i(grid.at("uLine"), Math.max(1, Math.round(cell.height / 20)));
    gl.uniform4fv(grid.at("uSelection"), this.selection);
    gl.uniform4fv(grid.at("uCursorColor"), unpack(header.cursorColor));
    gl.uniform4iv(grid.at("uCursor"), cursor);
    const { link } = state;
    gl.uniform3i(grid.at("uLink"), link?.row ?? -1, link?.start ?? 0, link?.end ?? 0);
    gl.uniform1i(grid.at("uLines"), 0);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);

    this.drawImages(width, height, (z) => z >= BEHIND_BACKGROUND && z < 0);

    grid.use();
    this.bindCells(grid);
    gl.uniform1i(grid.at("uLines"), 1);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);

    glyph.use();
    this.bindCells(glyph);
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, atlas.slotTexture);
    gl.uniform1i(glyph.at("uSlots"), 1);
    gl.activeTexture(gl.TEXTURE2);
    gl.bindTexture(gl.TEXTURE_2D_ARRAY, atlas.texture);
    gl.uniform1i(glyph.at("uAtlas"), 2);
    gl.uniform2i(glyph.at("uGrid"), header.cols, header.rows);
    gl.uniform2i(glyph.at("uCell"), cell.width, cell.height);
    gl.uniform2i(glyph.at("uPadding"), atlas.padding.x, atlas.padding.y);
    gl.uniform1i(glyph.at("uBlinkVisible"), Number(state.blinkVisible));
    gl.uniform4iv(glyph.at("uCursor"), cursor);
    gl.uniform4fv(glyph.at("uCursorText"), background);
    gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, header.cols * header.rows);
    gl.activeTexture(gl.TEXTURE0);

    this.drawImages(width, height, (z) => z >= 0);
  }

  dispose(): void {
    this.atlas?.dispose();
    this.dropImages(() => true);
    // Frees the context now. Browsers allow only a few at a time.
    this.gl.getExtension("WEBGL_lose_context")?.loseContext();
  }

  private addGlyphs(glyphs: Iterable<GlyphEntry>): void {
    if (!this.atlas) return;
    for (const glyph of glyphs) {
      if (this.atlas.add(glyph)) continue;
      if (!this.atlas.canGrow) return;
      this.atlas = this.atlas.grown();
      this.addGlyphs(this.glyphs.values());
      return;
    }
  }

  private uploadRows(frame: Frame): void {
    const { gl } = this;
    const { cols, rows } = frame.header;
    if (!this.cells || this.cells.cols !== cols || this.cells.rows !== rows) {
      if (this.cells) gl.deleteTexture(this.cells.texture);
      const texture = gl.createTexture();
      gl.bindTexture(gl.TEXTURE_2D, texture);
      gl.texStorage2D(gl.TEXTURE_2D, 1, gl.RGBA32UI, cols, rows);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
      this.cells = { texture, cols, rows };
      this.shownRows.clear();
    }
    gl.bindTexture(gl.TEXTURE_2D, this.cells.texture);
    for (const { y, cells } of frame.rows) {
      gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, y, cols, 1, gl.RGBA_INTEGER, gl.UNSIGNED_INT, cells);
      this.shownRows.set(y, cells.slice());
    }
  }

  private bindCells(program: Program): void {
    const { gl } = this;
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, this.cells?.texture ?? null);
    gl.uniform1i(program.at("uCells"), 0);
  }

  private setImages(placements: Placement[], uploads: ImageData32[]): void {
    const { gl } = this;
    this.placements = placements;
    const used = new Set(placements.map(({ image }) => image));
    this.dropImages((key) => !used.has(key));
    for (const { key, width, height, pixels } of uploads) {
      const texture = gl.createTexture();
      gl.bindTexture(gl.TEXTURE_2D, texture);
      gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, width, height, 0, gl.RGBA, gl.UNSIGNED_BYTE, pixels);
      gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false);
      gl.generateMipmap(gl.TEXTURE_2D);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
      this.images.set(key, { texture, width, height });
    }
  }

  private dropImages(shouldDrop: (key: string) => boolean): void {
    for (const [key, { texture }] of this.images) {
      if (!shouldDrop(key)) continue;
      this.gl.deleteTexture(texture);
      this.images.delete(key);
    }
  }

  private drawImages(width: number, height: number, inLayer: (z: number) => boolean): void {
    const placements = this.placements.filter(({ z }) => inLayer(z)).sort((a, b) => a.z - b.z);
    if (placements.length === 0) return;
    const { gl, image } = this;
    image.use();
    gl.activeTexture(gl.TEXTURE0);
    gl.uniform1i(image.at("uImage"), 0);
    for (const placement of placements) {
      const source = this.images.get(placement.image);
      if (!source) continue;
      gl.bindTexture(gl.TEXTURE_2D, source.texture);
      gl.uniform4f(
        image.at("uTarget"),
        (placement.x / width) * 2 - 1,
        1 - (placement.y / height) * 2,
        (placement.width / width) * 2,
        (-placement.height / height) * 2,
      );
      const { x, y, width: w, height: h } = placement.source;
      gl.uniform4f(image.at("uSource"), x / source.width, y / source.height, w / source.width, h / source.height);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    }
  }
}

class Program {
  private readonly program: WebGLProgram;
  private readonly locations = new Map<string, WebGLUniformLocation | null>();

  constructor(private readonly gl: WebGL2RenderingContext, vertex: string, fragment: string) {
    this.program = gl.createProgram();
    for (const [type, source] of [[gl.VERTEX_SHADER, vertex], [gl.FRAGMENT_SHADER, fragment]] as const) {
      const shader = gl.createShader(type);
      if (!shader) throw new Error("The graphics card stopped responding.");
      gl.shaderSource(shader, source);
      gl.compileShader(shader);
      gl.attachShader(this.program, shader);
    }
    gl.linkProgram(this.program);
    if (!gl.getProgramParameter(this.program, gl.LINK_STATUS) && !gl.isContextLost()) {
      const logs = gl.getAttachedShaders(this.program)?.map((shader) => gl.getShaderInfoLog(shader));
      throw new Error(`Could not prepare the terminal graphics. ${logs?.join(" ")}`);
    }
  }

  use(): void {
    this.gl.useProgram(this.program);
  }

  at(name: string): WebGLUniformLocation | null {
    let location = this.locations.get(name);
    if (location === undefined) {
      location = this.gl.getUniformLocation(this.program, name);
      this.locations.set(name, location);
    }
    return location;
  }
}

function unpack(color: number): Rgba {
  return [(color & 255) / 255, ((color >> 8) & 255) / 255, ((color >> 16) & 255) / 255, (color >>> 24) / 255];
}
