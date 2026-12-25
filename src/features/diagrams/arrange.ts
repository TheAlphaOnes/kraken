/** Places boxes in layers, so that arrows go one way and cross little. */

export interface Box {
  id: string;
  width: number;
  height: number;
}

interface Link {
  id: string;
  from: string;
  to: string;
}

interface Point {
  x: number;
  y: number;
}

/** Between two boxes of a layer. */
const GAP = 50;
/** The room of an arrow that passes a layer. */
const LANE = 24;
const ROUNDS = 6;

/** A box, or the place where a long arrow passes a layer. `size` is along the layer, `depth` across it. */
interface Node {
  id: string;
  size: number;
  depth: number;
  layer: number;
  at: number;
  isLane: boolean;
}

const mean = (values: number[]) => values.reduce((sum, value) => sum + value, 0) / values.length;

/** `bends` are the points between the ends of arrows that pass a layer. */
export function arrange(boxes: Box[], links: Link[], isDown: boolean, between: number) {
  const nodes = new Map<string, Node>(
    boxes.map(({ id, width, height }) => {
      const [size, depth] = isDown ? [width, height] : [height, width];
      return [id, { id, size, depth, layer: 0, at: 0, isLane: false }];
    }),
  );
  const forward = withoutCircles(boxes, links);
  // Each box is one layer after the last one that leads to it. Without circles this ends.
  for (let hasChanged = true; hasChanged;) {
    hasChanged = false;
    for (const { from, to } of forward) {
      const least = nodes.get(from)!.layer + 1;
      if (nodes.get(to)!.layer >= least) continue;
      nodes.get(to)!.layer = least;
      hasChanged = true;
    }
  }

  // A long arrow gets a place in each layer that it passes.
  const lanes = new Map<string, string[]>();
  const steps: { from: string; to: string }[] = [];
  for (const { id, from, to } of forward) {
    let last = from;
    for (let layer = nodes.get(from)!.layer + 1; layer < nodes.get(to)!.layer; layer++) {
      const lane = `${id} ${layer}`;
      nodes.set(lane, { id: lane, size: LANE, depth: 0, layer, at: 0, isLane: true });
      lanes.set(id, [...(lanes.get(id) ?? []), lane]);
      steps.push({ from: last, to: lane });
      last = lane;
    }
    steps.push({ from: last, to });
  }

  const layers: Node[][] = [];
  for (const node of nodes.values()) (layers[node.layer] ??= []).push(node);
  const near = new Map<string, Node[]>([...nodes.keys()].map((id) => [id, []]));
  for (const { from, to } of steps) {
    near.get(from)!.push(nodes.get(to)!);
    near.get(to)!.push(nodes.get(from)!);
  }
  layers.forEach((layer) => settle(layer, new Map()));
  for (let round = 0; round < ROUNDS; round++) {
    const isBack = round % 2 === 1;
    for (const layer of isBack ? [...layers].reverse() : layers) {
      const wanted = new Map<string, number>();
      for (const node of layer) {
        const others = near
          .get(node.id)!
          .filter((other) => (isBack ? other.layer > node.layer : other.layer < node.layer));
        if (others.length > 0) wanted.set(node.id, mean(others.map(({ at }) => at)));
      }
      layer.sort((a, b) => (wanted.get(a.id) ?? a.at) - (wanted.get(b.id) ?? b.at));
      settle(layer, wanted);
    }
  }

  const middles: number[] = [];
  let start = 0;
  for (const layer of layers) {
    const depth = Math.max(...layer.map((node) => node.depth));
    middles.push(start + depth / 2);
    start += depth + between;
  }
  const left = Math.min(...[...nodes.values()].map(({ at, size }) => at - size / 2));
  const middleOf = ({ at, layer }: Node): Point =>
    isDown ? { x: at - left, y: middles[layer] } : { x: middles[layer], y: at - left };
  const places = new Map(
    boxes.map(({ id, width, height }) => {
      const { x, y } = middleOf(nodes.get(id)!);
      return [id, { x: x - width / 2, y: y - height / 2 }];
    }),
  );
  const turned = new Set(forward.filter(({ isTurned }) => isTurned).map(({ id }) => id));
  const bends = new Map(
    [...lanes].map(([id, passed]) => {
      const points = passed.map((lane) => middleOf(nodes.get(lane)!));
      return [id, turned.has(id) ? points.reverse() : points];
    }),
  );
  return { places, bends };
}

/** Turns the arrows that lead back, such as the "no" of a loop. */
function withoutCircles(boxes: Box[], links: Link[]): (Link & { isTurned: boolean })[] {
  const state = new Map<string, "open" | "done">();
  const back = new Set<string>();
  const visit = (id: string) => {
    state.set(id, "open");
    for (const link of links) {
      if (link.from !== id) continue;
      if (state.get(link.to) === "open") back.add(link.id);
      else if (!state.has(link.to)) visit(link.to);
    }
    state.set(id, "done");
  };
  const isLedTo = new Set(links.map(({ to }) => to));
  // From the beginnings first, so that the arrow which leads back is the one that looks so.
  for (const { id } of [...boxes].sort((a, b) => Number(isLedTo.has(a.id)) - Number(isLedTo.has(b.id))))
    if (!state.has(id)) visit(id);
  return links.map((link) =>
    back.has(link.id) ? { ...link, from: link.to, to: link.from, isTurned: true } : { ...link, isTurned: false },
  );
}

/** Puts the boxes of a layer as near to their wanted places as their order and their sizes allow. */
function settle(layer: Node[], wanted: ReadonlyMap<string, number>): void {
  const targets = layer.map((node) => wanted.get(node.id) ?? node.at);
  layer.forEach((node, i) => {
    const before = layer[i - 1];
    const gap = before && (before.isLane || node.isLane ? GAP / 2 : GAP);
    const least = before ? before.at + before.size / 2 + gap + node.size / 2 : -Infinity;
    node.at = Math.max(targets[i], least);
  });
  const by = mean(layer.map((node, i) => targets[i] - node.at));
  layer.forEach((node) => (node.at += by));
}
