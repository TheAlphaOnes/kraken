import type { ElkExtendedEdge, ElkNode } from "elkjs/lib/elk-api";

/** Places all boxes, and leads the arrows around them in right angles, with room for their words. ELK does the work. */

export interface Point {
  x: number;
  y: number;
}

interface Size {
  width: number;
  height: number;
}

export interface Box extends Size {
  id: string;
  /** The area that it belongs to. */
  area?: string;
}

export interface Link {
  id: string;
  from: string;
  to: string;
  /** The room that its words need. */
  words?: Size;
}

/** The title of an area stands above its frame, always as large on the screen. */
const TITLE = 44;
const PADDING = 32;

const OPTIONS = {
  "elk.algorithm": "layered",
  "elk.edgeRouting": "ORTHOGONAL",
  "elk.hierarchyHandling": "INCLUDE_CHILDREN",
  "elk.json.edgeCoords": "ROOT",
  "elk.json.shapeCoords": "ROOT",
  "elk.edgeLabels.placement": "CENTER",
  "elk.layered.nodePlacement.strategy": "NETWORK_SIMPLEX",
  "elk.layered.nodePlacement.favorStraightEdges": "true",
  "elk.layered.thoroughness": "40",
};
/** Between boxes, and between an arrow and what it passes. */
const SPACES = {
  "elk.spacing.nodeNode": "48",
  "elk.spacing.edgeNode": "28",
  "elk.spacing.edgeEdge": "20",
  "elk.spacing.edgeLabel": "8",
  "elk.spacing.componentComponent": "80",
  "elk.layered.spacing.nodeNodeBetweenLayers": "56",
  "elk.layered.spacing.edgeNodeBetweenLayers": "28",
  "elk.layered.spacing.edgeEdgeBetweenLayers": "20",
};

/** `routes` go from edge to edge, `words` are the top left corners, and `areas` the frames around their boxes. */
export async function arrange(boxes: readonly Box[], links: readonly Link[], isDown: boolean) {
  // Large, and only needed when somebody draws.
  const { default: Elk } = await import("elkjs/lib/elk.bundled.js");
  const areas = [...new Set(boxes.flatMap(({ area }) => area ?? []))];
  const inArea = (wanted?: string) =>
    boxes.filter(({ area }) => area === wanted).map(({ id, width, height }) => ({ id: `box ${id}`, width, height }));
  const root = await new Elk().layout<ElkNode>({
    id: "root",
    layoutOptions: { ...OPTIONS, ...SPACES, "elk.direction": isDown ? "DOWN" : "RIGHT" },
    children: [
      ...inArea(),
      ...areas.map((area) => ({
        id: `area ${area}`,
        children: inArea(area),
        layoutOptions: {
          ...SPACES,
          "elk.padding": `[top=${TITLE + PADDING},left=${PADDING},bottom=${PADDING},right=${PADDING}]`,
        },
      })),
    ],
    edges: links.map(({ id, from, to, words }) => ({
      id,
      sources: [`box ${from}`],
      targets: [`box ${to}`],
      labels: words && [{ id: `words ${id}`, text: id, ...words }],
    })),
  });

  const nodes = (root.children ?? []).flatMap((node) => [node, ...(node.children ?? [])]);
  const rounded = ({ x = 0, y = 0 }: Partial<Point>): Point => ({ x: Math.round(x), y: Math.round(y) });
  const edges = (root.edges ?? []) as ElkExtendedEdge[];
  return {
    places: new Map(boxes.map(({ id }) => [id, rounded(nodes.find((node) => node.id === `box ${id}`)!)])),
    areas: new Map(
      areas.map((area) => {
        const { width = 0, height = 0, ...place } = nodes.find((node) => node.id === `area ${area}`)!;
        const { x, y } = rounded(place);
        return [area, { x, y: y + TITLE, width, height: height - TITLE }];
      }),
    ),
    routes: new Map(
      edges.flatMap(({ id, sections }) => {
        const [way] = sections ?? [];
        return way ? [[id, [way.startPoint, ...(way.bendPoints ?? []), way.endPoint]] as const] : [];
      }),
    ),
    words: new Map(edges.flatMap(({ id, labels }) => (labels?.[0] ? [[id, rounded(labels[0])] as const] : []))),
  };
}
