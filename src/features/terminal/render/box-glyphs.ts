/**
 * Draws lines, blocks and prompt shapes from geometry, not from a font. They
 * fill the cell exactly, so tables and progress bars have no gaps.
 */

type Context = OffscreenCanvasRenderingContext2D;

/** Weight of the up, right, down and left arm of U+2500 to U+257F:
 *  0 none, 1 light, 2 heavy, 3 double. Dashes, arcs and diagonals are separate. */
const ARMS = (
  "0101 0202 1010 2020 .... .... .... .... .... .... .... .... 0110 0210 0120 0220 " +
  "0011 0012 0021 0022 1100 1200 2100 2200 1001 1002 2001 2002 1110 1210 2110 1120 " +
  "2120 2210 1220 2220 1011 1012 2011 1021 2021 2012 1022 2022 0111 0112 0211 0212 " +
  "0121 0122 0221 0222 1101 1102 1201 1202 2101 2102 2201 2202 1111 1112 1211 1212 " +
  "2111 1121 2121 2112 2211 1122 1221 2212 1222 2122 2221 2222 .... .... .... .... " +
  "0303 3030 0310 0130 0330 0013 0031 0033 1300 3100 3300 1003 3001 3003 1310 3130 " +
  "3330 1013 3031 3033 0313 0131 0333 1303 3101 3303 1313 3131 3333 .... .... .... " +
  ".... .... .... .... 0001 1000 0100 0010 0002 2000 0200 0020 0201 1020 0102 2010"
).split(" ");

/** Dashes per cell, then whether they are heavy and vertical. */
const DASHES: Record<number, [count: number, heavy: boolean, vertical: boolean]> = {
  0x2504: [3, false, false], 0x2505: [3, true, false], 0x2506: [3, false, true], 0x2507: [3, true, true],
  0x2508: [4, false, false], 0x2509: [4, true, false], 0x250a: [4, false, true], 0x250b: [4, true, true],
  0x254c: [2, false, false], 0x254d: [2, true, false], 0x254e: [2, false, true], 0x254f: [2, true, true],
};

/** Quadrants of U+2596 to U+259F: 1 top left, 2 top right, 4 bottom left, 8 bottom right. */
const QUADRANTS = [4, 8, 1, 13, 9, 7, 11, 2, 6, 14];

/** Draws `text` into the cell at the origin. Returns false if it is not such a shape. */
export function drawBoxGlyph(context: Context, text: string, width: number, height: number): boolean {
  const code = text.codePointAt(0) ?? 0;
  if (text.length > (code > 0xffff ? 2 : 1)) return false;

  if (code >= 0x2500 && code <= 0x257f) drawLines(context, code, width, height);
  else if (code >= 0x2580 && code <= 0x259f) drawBlock(context, code, width, height);
  else if (code >= 0x2800 && code <= 0x28ff) drawBraille(context, code - 0x2800, width, height);
  else if (code >= 0xe0b0 && code <= 0xe0b7) drawPrompt(context, code, width, height);
  else if (code >= 0x1fb00 && code <= 0x1fb3b) drawSextant(context, code - 0x1fb00, width, height);
  else return false;
  return true;
}

function lineWidth(width: number): number {
  return Math.max(1, Math.round(width / 9));
}

function drawLines(context: Context, code: number, width: number, height: number) {
  const light = lineWidth(width);
  const heavy = light * 2;
  const middleX = Math.floor((width - light) / 2) + light / 2;
  const middleY = Math.floor((height - light) / 2) + light / 2;

  const dash = DASHES[code];
  if (dash) {
    const [count, isHeavy, vertical] = dash;
    const thickness = isHeavy ? heavy : light;
    const length = vertical ? height : width;
    const step = length / count;
    const gap = Math.max(1, Math.round(step / 3));
    for (let i = 0; i < count; i++) {
      const start = Math.round(i * step + gap / 2);
      const size = Math.max(1, Math.round(step - gap));
      if (vertical) context.fillRect(Math.round(middleX - thickness / 2), start, thickness, size);
      else context.fillRect(start, Math.round(middleY - thickness / 2), size, thickness);
    }
    return;
  }

  if (code >= 0x256d && code <= 0x2573) {
    context.lineWidth = light;
    context.beginPath();
    if (code <= 0x2570) {
      const toRight = code === 0x256d || code === 0x2570;
      const toBottom = code === 0x256d || code === 0x256e;
      const endX = toRight ? width : 0;
      const endY = toBottom ? height : 0;
      const radius = Math.min(width, height) / 2;
      context.moveTo(middleX, endY);
      context.lineTo(middleX, middleY + (toBottom ? radius : -radius));
      context.quadraticCurveTo(middleX, middleY, middleX + (toRight ? radius : -radius), middleY);
      context.lineTo(endX, middleY);
    }
    if (code === 0x2571 || code === 0x2573) {
      context.moveTo(width, 0);
      context.lineTo(0, height);
    }
    if (code === 0x2572 || code === 0x2573) {
      context.moveTo(0, 0);
      context.lineTo(width, height);
    }
    context.stroke();
    return;
  }

  const arms = [...ARMS[code - 0x2500]].map(Number);
  const spread = light * 1.5; // Half the distance between the centers of a double line.

  arms.forEach((weight, direction) => {
    if (weight === 0) return;
    const across = [arms[(direction + 1) % 4], arms[(direction + 3) % 4]];
    const opposite = arms[(direction + 2) % 4];
    const strands = weight === 3 ? [-spread, spread] : [0];
    const thickness = weight === 2 ? heavy : light;

    for (const offset of strands) {
      // How far the line runs past the middle. Negative stops before it.
      const reach = reachPastMiddle(offset, across, opposite, light, heavy, spread);
      fillArm(direction, offset, thickness, reach);
    }
  });

  /** `across` holds the arm clockwise of this one, then the other one. */
  function reachPastMiddle(
    offset: number,
    across: number[],
    opposite: number,
    light: number,
    heavy: number,
    spread: number,
  ): number {
    const thickest = Math.max(...across);
    if (thickest === 0) return light / 2;
    if (thickest < 3) return (thickest === 2 ? heavy : light) / 2;
    if (offset === 0) {
      if (opposite !== 0) return light / 2;
      return across[0] === 3 && across[1] === 3 ? -spread + light / 2 : spread + light / 2;
    }
    const near = offset > 0 ? across[0] : across[1];
    if (near === 3) return -spread + light / 2;
    return opposite === 3 ? light / 2 : spread + light / 2;
  }

  function fillArm(direction: number, offset: number, thickness: number, reach: number) {
    const half = thickness / 2;
    // Offsets are measured clockwise: an up arm has its positive side at the right.
    if (direction === 0) rect(middleX + offset - half, 0, middleX + offset + half, middleY + reach);
    if (direction === 1) rect(middleX - reach, middleY + offset - half, width, middleY + offset + half);
    if (direction === 2) rect(middleX - offset - half, middleY - reach, middleX - offset + half, height);
    if (direction === 3) rect(0, middleY - offset - half, middleX + reach, middleY - offset + half);
  }

  function rect(left: number, top: number, right: number, bottom: number) {
    const [l, t] = [Math.round(left), Math.round(top)];
    context.fillRect(l, t, Math.round(right) - l, Math.round(bottom) - t);
  }
}

function drawBlock(context: Context, code: number, width: number, height: number) {
  const x = (share: number) => Math.round(width * share);
  const y = (share: number) => Math.round(height * share);

  if (code === 0x2580) context.fillRect(0, 0, width, y(1 / 2));
  else if (code <= 0x2588) {
    const top = y(1 - (code - 0x2580) / 8);
    context.fillRect(0, top, width, height - top);
  } else if (code <= 0x258f) context.fillRect(0, 0, x((0x2590 - code) / 8), height);
  else if (code === 0x2590) context.fillRect(x(1 / 2), 0, width - x(1 / 2), height);
  else if (code <= 0x2593) {
    context.globalAlpha = (code - 0x2590) / 4;
    context.fillRect(0, 0, width, height);
    context.globalAlpha = 1;
  } else if (code === 0x2594) context.fillRect(0, 0, width, y(1 / 8));
  else if (code === 0x2595) context.fillRect(x(7 / 8), 0, width - x(7 / 8), height);
  else fillGrid(context, QUADRANTS[code - 0x2596], 2, width, height);
}

function drawSextant(context: Context, index: number, width: number, height: number) {
  // The block leaves out the patterns that exist as half blocks.
  let pattern = index + 1;
  if (pattern >= 21) pattern++;
  if (pattern >= 42) pattern++;
  fillGrid(context, pattern, 3, width, height);
}

/** Fills the cells of a two column grid whose bits are set, row by row. */
function fillGrid(context: Context, bits: number, rows: number, width: number, height: number) {
  const middle = Math.round(width / 2);
  for (let i = 0; i < rows * 2; i++) {
    if ((bits & (1 << i)) === 0) continue;
    const row = i >> 1;
    const top = Math.round((row * height) / rows);
    const bottom = Math.round(((row + 1) * height) / rows);
    const left = i % 2 === 0 ? 0 : middle;
    context.fillRect(left, top, i % 2 === 0 ? middle : width - middle, bottom - top);
  }
}

function drawBraille(context: Context, bits: number, width: number, height: number) {
  const DOTS = [[0, 0], [0, 1], [0, 2], [1, 0], [1, 1], [1, 2], [0, 3], [1, 3]];
  const size = Math.max(1, Math.round(Math.min(width / 4, height / 8)));
  DOTS.forEach(([column, row], bit) => {
    if ((bits & (1 << bit)) === 0) return;
    const x = Math.round(((column * 2 + 1) * width) / 4 - size / 2);
    const y = Math.round(((row * 2 + 1) * height) / 8 - size / 2);
    context.fillRect(x, y, size, size);
  });
}

function drawPrompt(context: Context, code: number, width: number, height: number) {
  const pointsLeft = (code & 2) !== 0;
  const outline = (code & 1) !== 0;
  if (pointsLeft) {
    context.translate(width, 0);
    context.scale(-1, 1);
  }
  context.beginPath();
  context.moveTo(0, 0);
  if (code < 0xe0b4) context.lineTo(width, height / 2);
  else context.ellipse(0, height / 2, width, height / 2, 0, -Math.PI / 2, Math.PI / 2);
  context.lineTo(0, height);
  if (outline) {
    context.lineWidth = lineWidth(width);
    context.stroke();
  } else context.fill();
}
