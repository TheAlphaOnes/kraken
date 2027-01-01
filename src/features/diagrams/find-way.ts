import type { Box, Point } from "./arrange";

/** Leads one arrow around boxes that must stay where they are, with few corners. */

/** From a box to the nearest line that an arrow may take. */
const CLEAR = 24;
const CORNER = 60;
/** On top of another arrow, nobody can tell them apart. */
const SHARED = 400;
const CROSSING = 30;

type Placed = Box & Point;
type Line = readonly [Point, Point];

export const linesOf = (way: readonly Point[]): Line[] => way.slice(1).map((point, i) => [way[i], point]);

const between = (value: number, a: number, b: number) => value > Math.min(a, b) && value < Math.max(a, b);
const overlap = (a: number, b: number, c: number, d: number) =>
  Math.min(Math.max(a, b), Math.max(c, d)) - Math.max(Math.min(a, b), Math.min(c, d));

/** Whether a straight line goes through the inside of a box. */
export function crosses([a, b]: Line, { x, y, width, height }: Point & { width: number; height: number }): boolean {
  return (
    Math.max(a.x, b.x) > x &&
    Math.min(a.x, b.x) < x + width &&
    Math.max(a.y, b.y) > y &&
    Math.min(a.y, b.y) < y + height
  );
}

/** What it costs to go along this line, next to the arrows that are there. */
function costOf([a, b]: Line, taken: readonly Line[]): number {
  const isFlat = a.y === b.y;
  let cost = Math.abs(a.x - b.x) + Math.abs(a.y - b.y);
  for (const [c, d] of taken) {
    const isSame = (c.y === d.y) === isFlat;
    if (isSame && Math.abs(isFlat ? a.y - c.y : a.x - c.x) < 10) {
      if ((isFlat ? overlap(a.x, b.x, c.x, d.x) : overlap(a.y, b.y, c.y, d.y)) > 0) cost += SHARED;
    } else if (
      !isSame &&
      (isFlat ? between(c.x, a.x, b.x) && between(a.y, c.y, d.y) : between(c.y, a.y, b.y) && between(a.x, c.x, d.x))
    )
      cost += CROSSING;
  }
  return cost;
}

/** Where arrows can begin at a box, each with the first point outside of it. */
function gates({ x, y, width, height }: Placed): { at: Point; out: Point }[] {
  return [0.5, 0.25, 0.75].flatMap((part) => {
    const [alongX, alongY] = [Math.round(x + width * part), Math.round(y + height * part)];
    return [
      { at: { x: alongX, y }, out: { x: alongX, y: y - CLEAR } },
      { at: { x: alongX, y: y + height }, out: { x: alongX, y: y + height + CLEAR } },
      { at: { x, y: alongY }, out: { x: x - CLEAR, y: alongY } },
      { at: { x: x + width, y: alongY }, out: { x: x + width + CLEAR, y: alongY } },
    ];
  });
}

/** From edge to edge. Null when there is no way, such as between boxes that touch. */
export function findWay(from: Placed, to: Placed, boxes: readonly Placed[], taken: readonly Line[]): Point[] | null {
  const walls = boxes.map(({ x, y, width, height }) => ({
    x: x - CLEAR + 1,
    y: y - CLEAR + 1,
    width: width + 2 * CLEAR - 2,
    height: height + 2 * CLEAR - 2,
  }));
  const isOpen = ({ x, y }: Point) =>
    !walls.some((wall) => x > wall.x && x < wall.x + wall.width && y > wall.y && y < wall.y + wall.height);
  const starts = gates(from).filter(({ out }) => isOpen(out));
  const goals = gates(to).filter(({ out }) => isOpen(out));
  if (starts.length === 0 || goals.length === 0) return null;

  const outs = [...starts, ...goals].map(({ out }) => out);
  const sorted = (values: number[]) => [...new Set(values)].sort((a, b) => a - b);
  const xs = sorted([...outs.map(({ x }) => x), ...boxes.flatMap(({ x, width }) => [x - CLEAR, x + width + CLEAR])]);
  const ys = sorted([...outs.map(({ y }) => y), ...boxes.flatMap(({ y, height }) => [y - CLEAR, y + height + CLEAR])]);

  // One state for each corner of the grid and each direction, because a turn costs something.
  const stateOf = (column: number, row: number, isFlat: boolean) => (row * xs.length + column) * 2 + Number(isFlat);
  const pointOf = (state: number): Point => {
    const corner = state >> 1;
    return { x: xs[corner % xs.length], y: ys[Math.floor(corner / xs.length)] };
  };
  const placeOf = ({ x, y }: Point, isFlat: boolean) => stateOf(xs.indexOf(x), ys.indexOf(y), isFlat);
  const costs = new Map<number, number>();
  const cameFrom = new Map<number, number>();
  const open = new Set<number>();
  const begin = new Map<number, Point>();
  starts.forEach(({ at, out }, i) => {
    const state = placeOf(out, at.y === out.y);
    // The middle of a side comes first.
    const cost = costOf([at, out], taken) + (i >= 4 ? CORNER / 2 : 0);
    if (cost >= (costs.get(state) ?? Infinity)) return;
    costs.set(state, cost);
    begin.set(state, at);
    open.add(state);
  });
  const ends = new Map<number, { at: Point; cost: number }>();
  goals.forEach(({ at, out }, i) => {
    const cost = costOf([out, at], taken) + (i >= 4 ? CORNER / 2 : 0);
    const state = placeOf(out, at.y === out.y);
    if (cost < (ends.get(state)?.cost ?? Infinity)) ends.set(state, { at, cost });
  });

  let best: { state: number; cost: number } | null = null;
  while (open.size > 0) {
    let current = -1;
    for (const state of open) if (current < 0 || costs.get(state)! < costs.get(current)!) current = state;
    open.delete(current);
    const cost = costs.get(current)!;
    if (best && cost >= best.cost) break;
    const end = ends.get(current);
    if (end && (!best || cost + end.cost < best.cost)) best = { state: current, cost: cost + end.cost };
    const corner = current >> 1;
    const [column, row, isFlat] = [corner % xs.length, Math.floor(corner / xs.length), current % 2 === 1];
    const reach = (next: number, by: number) => {
      if (cost + by >= (costs.get(next) ?? Infinity)) return;
      costs.set(next, cost + by);
      cameFrom.set(next, current);
      open.add(next);
    };
    reach(stateOf(column, row, !isFlat), CORNER);
    for (const by of [-1, 1]) {
      const [nextColumn, nextRow] = isFlat ? [column + by, row] : [column, row + by];
      if (xs[nextColumn] === undefined || ys[nextRow] === undefined) continue;
      const line: Line = [pointOf(current), { x: xs[nextColumn], y: ys[nextRow] }];
      if (!walls.some((wall) => crosses(line, wall))) reach(stateOf(nextColumn, nextRow, isFlat), costOf(line, taken));
    }
  }
  if (!best) return null;

  const way = [ends.get(best.state)!.at];
  let state: number | undefined = best.state;
  let first = state;
  for (; state !== undefined; state = cameFrom.get(state)) way.push(pointOf((first = state)));
  way.push(begin.get(first)!);
  return straight(way.reverse());
}

/** A shorter step to the side only looks like a mistake. */
const SHORTEST = 14;

/**
 * Only the corners, in whole pixels and without tiny steps. OpenDraw draws even a part of a pixel to the side as a
 * corner, and then the whole line leans.
 */
export function straight(way: readonly Point[]): Point[] {
  let points = corners(way.map(({ x, y }) => ({ x: Math.round(x), y: Math.round(y) })));
  for (let i = 1; i < points.length - 2; i++) {
    const [a, b] = [points[i], points[i + 1]];
    if (Math.abs(a.x - b.x) + Math.abs(a.y - b.y) >= SHORTEST) continue;
    // The line before the step moves over to the one after it.
    points = corners(
      points.map((point, at) => {
        if (at !== i && at !== i - 1) return point;
        return a.y === b.y ? { x: b.x, y: point.y } : { x: point.x, y: b.y };
      }),
    );
    i = 0;
  }
  return points;
}

function corners(way: readonly Point[]): Point[] {
  const moves = way.filter((point, i) => i === 0 || point.x !== way[i - 1].x || point.y !== way[i - 1].y);
  return moves.filter((point, i) => {
    const [before, after] = [moves[i - 1], moves[i + 1]];
    if (!before || !after) return true;
    return !((before.x === point.x && point.x === after.x) || (before.y === point.y && point.y === after.y));
  });
}
