const HEADER = `#version 300 es
precision highp float;
precision highp int;
precision highp usampler2D;
precision highp sampler2DArray;
`;

/** Bits of the first word of a cell. Same as \`flag\` in \`frame.rs\`. */
const CELL = `
const uint GLYPH = 0xFFFFFu;
const uint WIDE = 1u << 20;
const uint SELECTED = 1u << 21;
const uint BLINK = 1u << 22;
const uint STRIKETHROUGH = 1u << 23;
const uint OVERLINE = 1u << 24;
const uint UNDERLINE_SHIFT = 25u;

vec4 color(uint packed) {
  return vec4(packed & 255u, (packed >> 8) & 255u, (packed >> 16) & 255u, packed >> 24) / 255.0;
}
`;

export const GRID_VERTEX = `${HEADER}
void main() {
  vec2 corner = vec2(gl_VertexID & 1, gl_VertexID >> 1);
  gl_Position = vec4(corner * 4.0 - 1.0, 0.0, 1.0);
}`;

/** Cell backgrounds, or the lines on top of them. One draw for the whole grid. */
export const GRID_FRAGMENT = `${HEADER}${CELL}
uniform usampler2D uCells;
uniform ivec2 uCell;
uniform int uHeight;
uniform int uBaseline;
uniform int uLine;
uniform bool uLines;
uniform vec4 uSelection;
uniform vec4 uCursorColor;
uniform ivec4 uCursor; // Column, row, width in cells, shape.
uniform ivec3 uLink; // Row, first column, last column.
out vec4 result;

const int BAR = 0, BLOCK = 1, UNDERLINE = 2, HOLLOW = 3;

bool onUnderline(uint style, ivec2 at, ivec2 pixel) {
  int y = at.y - uBaseline - uLine;
  bool first = y >= 0 && y < uLine;
  if (style == 1u) return first;
  if (style == 2u) return first || (y >= uLine * 2 && y < uLine * 3);
  if (style == 3u) {
    float wave = sin(float(pixel.x) * 6.2831853 / float(uCell.x)) * float(uLine);
    return abs(float(y) - float(uLine) - wave) < float(uLine) * 0.8;
  }
  if (style == 4u) return first && (pixel.x / uLine) % 2 == 0;
  return first && (at.x * 4 / uCell.x) % 2 == 0;
}

void main() {
  ivec2 pixel = ivec2(int(gl_FragCoord.x), uHeight - 1 - int(gl_FragCoord.y));
  ivec2 place = pixel / uCell;
  ivec2 at = pixel - place * uCell;
  uvec4 cell = texelFetch(uCells, place, 0);
  bool underCursor = place.y == uCursor.y && place.x >= uCursor.x && place.x < uCursor.x + uCursor.z;

  if (!uLines) {
    vec4 fill = color(cell.b);
    if ((cell.r & SELECTED) != 0u) fill = uSelection;
    if (underCursor && uCursor.w == BLOCK) fill = uCursorColor;
    if (fill.a == 0.0) discard;
    result = vec4(fill.rgb * fill.a, fill.a);
    return;
  }

  if (underCursor) {
    int x = pixel.x - uCursor.x * uCell.x;
    int right = uCursor.z * uCell.x - 1 - x;
    bool edge = x < uLine || right < uLine || at.y < uLine || uCell.y - 1 - at.y < uLine;
    if ((uCursor.w == BAR && x < uLine * 2)
      || (uCursor.w == UNDERLINE && uCell.y - 1 - at.y < uLine * 2)
      || (uCursor.w == HOLLOW && edge)) {
      result = uCursorColor;
      return;
    }
  }

  uint underline = (cell.r >> UNDERLINE_SHIFT) & 7u;
  bool link = place.y == uLink.x && place.x >= uLink.y && place.x <= uLink.z;
  if (link && underline == 0u) underline = 1u;
  vec4 line = vec4(0.0);
  if (underline != 0u && onUnderline(underline, at, pixel)) line = color(cell.a != 0u ? cell.a : cell.g);
  int middle = uBaseline * 2 / 3;
  if ((cell.r & STRIKETHROUGH) != 0u && at.y >= middle && at.y < middle + uLine) line = color(cell.g);
  if ((cell.r & OVERLINE) != 0u && at.y < uLine) line = color(cell.g);
  if (line.a == 0.0) discard;
  result = vec4(line.rgb * line.a, line.a);
}`;

/** One instance for each cell. Cells without a glyph collapse to nothing. */
export const GLYPH_VERTEX = `${HEADER}${CELL}
uniform usampler2D uCells;
uniform usampler2D uSlots;
uniform ivec2 uGrid;
uniform ivec2 uCell;
uniform ivec2 uPadding;
uniform bool uBlinkVisible;
uniform ivec4 uCursor;
uniform vec4 uCursorText;
flat out vec4 vColor;
flat out int vLayer;
flat out int vIsColor;
out vec2 vTexel;

void main() {
  ivec2 place = ivec2(gl_InstanceID % uGrid.x, gl_InstanceID / uGrid.x);
  uvec4 cell = texelFetch(uCells, place, 0);
  int glyph = int(cell.r & GLYPH);
  gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
  if (glyph == 0 || ((cell.r & BLINK) != 0u && !uBlinkVisible)) return;

  uvec4 slot = texelFetch(uSlots, ivec2(glyph % 1024, glyph / 1024), 0);
  int cells = (cell.r & WIDE) != 0u ? 2 : 1;
  ivec2 size = ivec2(uCell.x * cells, uCell.y) + uPadding * 2;
  ivec2 corner = ivec2(gl_VertexID & 1, gl_VertexID >> 1) * size;
  vec2 pixel = vec2(place * uCell - uPadding + corner);
  vec2 clip = pixel / vec2(uGrid * uCell) * 2.0 - 1.0;
  gl_Position = vec4(clip.x, -clip.y, 0.0, 1.0);

  vTexel = vec2(ivec2(slot.xy) + corner);
  vLayer = int(slot.z);
  vIsColor = int(slot.w);
  vColor = color(cell.g);
  bool underBlock = uCursor.w == 1 && place.y == uCursor.y && place.x == uCursor.x;
  if (underBlock) vColor = uCursorText;
}`;

export const GLYPH_FRAGMENT = `${HEADER}
uniform sampler2DArray uAtlas;
flat in vec4 vColor;
flat in int vLayer;
flat in int vIsColor;
in vec2 vTexel;
out vec4 result;

void main() {
  vec4 texel = texelFetch(uAtlas, ivec3(ivec2(vTexel), vLayer), 0);
  result = vIsColor == 1 ? texel * vColor.a : vec4(vColor.rgb, 1.0) * (texel.a * vColor.a);
}`;

export const IMAGE_VERTEX = `${HEADER}
uniform vec4 uTarget; // Left, top, width, height in clip space.
uniform vec4 uSource; // The same in texture space.
out vec2 vPoint;

void main() {
  vec2 corner = vec2(gl_VertexID & 1, gl_VertexID >> 1);
  vPoint = uSource.xy + corner * uSource.zw;
  gl_Position = vec4(uTarget.xy + corner * uTarget.zw, 0.0, 1.0);
}`;

export const IMAGE_FRAGMENT = `${HEADER}
uniform sampler2D uImage;
in vec2 vPoint;
out vec4 result;
void main() { result = texture(uImage, vPoint); }`;
