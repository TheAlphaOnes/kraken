import {
  COLOR_PALETTE,
  bindingAt,
  containerSizeForText,
  fontCss,
  getCommonBounds,
  isBindableShape,
  isBoundText,
  isLinearElement,
  isFrameElement,
  isTextContainer,
  layoutBoundText,
  layoutText,
  newElement,
  newFrameElement,
  newLinearElement,
  newTextElement,
  outlineIntersections,
  resolveTipBinding,
  scenePointOf,
  wrapText,
  type OpenDrawBinding,
  type OpenDrawElement,
  type OpenDrawLinearElement,
  type Point,
} from "@opendrawjs/core";
import { arrange, type Box, type Link } from "./arrange";
import { crosses, findWay, linesOf, straight } from "./find-way";

/**
 * What an agent says about a drawing, turned into elements. It names shapes and what is
 * connected. The places, the sizes and the ties between arrows and shapes are made here.
 */

const KINDS = ["rectangle", "ellipse", "diamond", "stickynote", "text"] as const;
const COLORS = ["gray", "red", "pink", "violet", "blue", "cyan", "teal", "green", "yellow", "orange"] as const;
const HEADS = ["end", "both", "none"] as const;

interface ShapeWish {
  id: string;
  kind?: (typeof KINDS)[number];
  text?: string;
  color?: (typeof COLORS)[number];
  /** The name of the area that it belongs to. Empty takes it out. */
  area?: string;
}

interface ArrowWish {
  id?: string;
  from: string;
  to: string;
  text?: string;
  color?: (typeof COLORS)[number];
  dashed?: boolean;
  heads?: (typeof HEADS)[number];
}

export interface DrawingWish {
  shapes?: ShapeWish[];
  arrows?: ArrowWish[];
  remove?: string[];
  direction?: "down" | "right";
  /** Gives every shape a new place. */
  arrange?: boolean;
}

const FONT_SIZE = 20;
const WIDEST_TEXT = 220;
const LEAST = { width: 120, height: 60 };
const NOTE_SIZE = 180;
/** Between what is there and what comes new. */
const APART = 110;
/** The words on an arrow are smaller than those in a shape. */
const SMALL = 16;
const WIDEST_WORDS = 170;
/** More cannot be read at one look. */
const MOST_SHAPES = 16;

const labelOf = (id: string) => `${id}-text`;
const ends = ({ startBinding, endBinding }: OpenDrawLinearElement) =>
  [startBinding, endBinding].flatMap((binding) => (binding ? [binding.elementId] : []));

/** Throws with words that the agent can act on. */
function check({ shapes = [], arrows = [], remove = [] }: DrawingWish): void {
  const oneOf = (value: unknown, allowed: readonly string[], name: string) => {
    if (value !== undefined && !allowed.includes(value as string))
      throw new Error(`“${String(value)}” is no ${name}. There are: ${allowed.join(", ")}.`);
  };
  if (![shapes, arrows, remove].every(Array.isArray)) throw new Error("shapes, arrows and remove are lists.");
  for (const shape of shapes) {
    if (typeof shape.id !== "string" || !shape.id) throw new Error("Each shape needs an id.");
    oneOf(shape.kind, KINDS, "kind");
    oneOf(shape.color, COLORS, "color");
    if (shape.area !== undefined && typeof shape.area !== "string")
      throw new Error(`The area of “${shape.id}” is no name.`);
  }
  for (const arrow of arrows) {
    if (typeof arrow.from !== "string" || typeof arrow.to !== "string")
      throw new Error("Each arrow needs from and to, with the ids of shapes.");
    oneOf(arrow.color, COLORS, "color");
    oneOf(arrow.heads, HEADS, "kind of heads");
  }
}

/** The size of a shape around its text. */
function sizeFor(kind: (typeof KINDS)[number], text: string) {
  if (kind === "stickynote") return { width: NOTE_SIZE, height: NOTE_SIZE };
  const wrapped = wrapText(text, "hand", FONT_SIZE, WIDEST_TEXT);
  const { width, height } = layoutText(wrapped, "hand", FONT_SIZE);
  if (kind === "text") return { width, height };
  return {
    // A bit more, because the font can be measured a little differently when it is drawn.
    width: Math.max(LEAST.width, containerSizeForText(width + 24, kind)),
    height: Math.max(LEAST.height, containerSizeForText(height + 12, kind)),
  };
}

const styleOf = (color?: ShapeWish["color"]) =>
  color && { strokeColor: COLOR_PALETTE[color][4], backgroundColor: COLOR_PALETTE[color][1] };

/**
 * A mark on each shape that the app placed: its seed, which only changes how the line looks, is made from the place.
 * One that does not fit was moved by the user, or is theirs.
 */
const markOf = ({ x, y }: Point) => (Math.imul(Math.round(x) ^ 0x9e3779b9, 0x01000193) ^ Math.round(y)) >>> 1;
const isOurs = (shape: OpenDrawElement) => shape.seed === markOf(shape);

const areaId = (name: string) => `area-${name}`;

export async function changeDrawing(before: readonly OpenDrawElement[], wish: DrawingWish): Promise<OpenDrawElement[]> {
  check(wish);
  const { shapes = [], arrows = [], remove = [] } = wish;
  const all = new Map(before.map((element) => [element.id, element]));
  const missing = remove.filter((id) => !all.has(id));
  if (missing.length > 0) throw new Error(`There is no ${missing.join(", ")} to remove.`);

  const drop = (id: string) => {
    all.delete(id);
    all.delete(labelOf(id));
    for (const other of [...all.values()]) {
      if (isBoundText(other) && other.containerId === id) all.delete(other.id);
      else if (isLinearElement(other) && ends(other).includes(id)) drop(other.id);
    }
  };
  remove.forEach(drop);

  // Shapes
  const unplaced = new Set<string>();
  for (const wished of shapes) {
    const known = all.get(wished.id);
    if (known && isLinearElement(known)) throw new Error(`“${wished.id}” is an arrow already. Take another id.`);
    const label = [...all.values()].find((other) => isBoundText(other) && other.containerId === wished.id);
    const own = known?.type === "text" ? known : label?.type === "text" ? label : null;
    const text = wished.text ?? own?.originalText ?? "";
    const kind = wished.kind ?? (KINDS.find((kind) => kind === known?.type) || "rectangle");
    if (kind === "text" && !text) throw new Error(`“${wished.id}” is a text without words.`);
    const isNewSize = !known || known.type !== kind || (wished.text !== undefined && wished.text !== own?.originalText);
    const size = isNewSize ? sizeFor(kind, text) : { width: known.width, height: known.height };
    const place = {
      id: wished.id,
      x: known?.x ?? 0,
      y: known?.y ?? 0,
      ...size,
      seed: known?.seed,
      frameId: wished.area === undefined ? (known?.frameId ?? null) : wished.area ? areaId(wished.area) : null,
    };
    if (wished.area && !all.has(areaId(wished.area)))
      all.set(
        areaId(wished.area),
        newFrameElement({ id: areaId(wished.area), x: 0, y: 0, width: 1, height: 1, name: wished.area }),
      );
    if (!known) unplaced.add(wished.id);
    const old = known && { strokeColor: known.strokeColor, backgroundColor: known.backgroundColor };
    const style = styleOf(wished.color) ?? old;
    if (kind === "text") {
      const wrapped = wrapText(text, "hand", FONT_SIZE, WIDEST_TEXT);
      all.set(
        wished.id,
        newTextElement({ ...place, text: wrapped, style: style && { strokeColor: style.strokeColor } }),
      );
      if (label) all.delete(label.id);
      continue;
    }
    all.set(wished.id, newElement(kind, { ...place, style, roundness: kind === "ellipse" ? undefined : "round" }));
    if (label) all.delete(label.id);
    if (text)
      all.set(
        labelOf(wished.id),
        newTextElement({
          id: labelOf(wished.id),
          x: 0,
          y: 0,
          text,
          containerId: wished.id,
          verticalAlign: "middle",
          textStyle: { textAlign: "center", fontSize: FONT_SIZE, fontFamily: "hand" },
        }),
      );
  }

  // Arrows
  const touched = new Set(shapes.map(({ id }) => id));
  const labels = new Map<string, string>();
  for (const wished of arrows) {
    for (const id of [wished.from, wished.to]) {
      const shape = all.get(id);
      if (!shape || !isBindableShape(shape)) {
        const ids = [...all.values()]
          .filter((one) => isBindableShape(one) && !isArrowLabel(one, all))
          .map(({ id }) => id);
        throw new Error(
          `An arrow needs the shape “${id}”, which is not there. There are: ${ids.join(", ") || "none"}.`,
        );
      }
    }
    const id = wished.id ?? `${wished.from}-to-${wished.to}`;
    const known = all.get(id);
    if (known && !isLinearElement(known)) throw new Error(`“${id}” is a shape already. Take another id for the arrow.`);
    const heads = wished.heads ?? "end";
    const arrow = newLinearElement("arrow", {
      id,
      x: 0,
      y: 0,
      points: [
        { x: 0, y: 0 },
        { x: 1, y: 1 },
      ],
      style: {
        ...(wished.color && { strokeColor: COLOR_PALETTE[wished.color][4] }),
        strokeStyle: wished.dashed ? "dashed" : "solid",
      },
      elbowed: true,
      startArrowhead: heads === "both" ? "arrow" : null,
      endArrowhead: heads === "none" ? null : "arrow",
    }) as OpenDrawLinearElement;
    const middle = (elementId: string): OpenDrawBinding => ({ elementId, fixedPoint: [0.5001, 0.5001], mode: "orbit" });
    all.delete(id); // Goes in front of the shapes.
    all.set(id, { ...arrow, startBinding: middle(wished.from), endBinding: middle(wished.to) } as OpenDrawElement);
    touched.add(id);
    if (wished.text !== undefined) labels.set(id, wished.text);
  }

  // Words in their shapes, which can grow
  const fitWords = () => {
    for (const text of [...all.values()]) {
      if (!isBoundText(text)) continue;
      const container = all.get(text.containerId);
      if (!container || !isTextContainer(container) || !touched.has(container.id)) continue;
      const layout = layoutBoundText(text, container);
      all.set(text.id, { ...text, ...layout.text, frameId: container.frameId });
      if (layout.container) all.set(container.id, { ...container, ...layout.container } as OpenDrawElement);
    }
  };
  fitWords();

  // Places
  const isDown = wish.direction !== "right";
  const shapesNow = () =>
    [...all.values()].filter((element) => isBindableShape(element) && !isArrowLabel(element, all));
  const linked = () => [...all.values()].filter(isLinearElement);
  const wordsOf = (id: string) => {
    const old = all.get(labelOf(id));
    return labels.get(id) ?? (old?.type === "text" ? old.originalText : "");
  };
  const place = (id: string, { x, y }: Point) => {
    all.set(id, { ...all.get(id)!, x, y, seed: markOf({ x, y }) });
    touched.add(id);
  };
  const areaOf = ({ frameId }: OpenDrawElement) => (frameId && all.has(frameId) ? frameId : undefined);
  const planFor = (wanted: readonly OpenDrawElement[]) => {
    const inside = new Set(wanted.map(({ id }) => id));
    const links = linked().flatMap((arrow): Link[] => {
      const [from, to] = ends(arrow);
      if (!from || !to || !inside.has(from) || !inside.has(to)) return [];
      const words = wordsOf(arrow.id);
      return [{ id: arrow.id, from, to, words: words ? sizeOfWords(words) : undefined }];
    });
    const boxes = wanted.map((shape): Box => {
      const { id, width, height } = shape;
      return { id, width, height, area: areaOf(shape) };
    });
    return arrange(boxes, links, isDown);
  };

  // What the user moved or drew stays where it is. Without that, everything gets the best place.
  const isFree = wish.arrange || shapesNow().every((shape) => unplaced.has(shape.id) || isOurs(shape));
  if (isFree && shapesNow().length > 0) {
    const plan = await planFor(shapesNow());
    for (const [id, point] of plan.places) place(id, point);
    for (const [id, box] of plan.areas) all.set(id, { ...all.get(id)!, ...box } as OpenDrawElement);
    fitWords();
    for (const arrow of linked()) {
      const way = plan.routes.get(arrow.id);
      if (way) lead(all, arrow, way, wordsOf(arrow.id), plan.words.get(arrow.id));
    }
  } else if (!isFree) {
    placeBesideKnown(all, shapesNow(), unplaced, isDown, touched, place);
    const wanted = shapesNow().filter(({ id }) => unplaced.has(id));
    if (wanted.length > 0) {
      const plan = await planFor(wanted);
      const { x1, y2 } = getCommonBounds(shapesNow().filter(({ id }) => !unplaced.has(id)));
      for (const [id, { x, y }] of plan.places) place(id, { x: Math.round(x1 + x), y: Math.round(y2 + APART + y) });
    }
    fitWords();
    leadAround(all, shapesNow(), linked(), touched, wordsOf);
    for (const area of [...all.values()].filter(isFrameElement)) fitArea(all, area.id);
  }

  // An area without shapes is none. A frame that the user drew stays.
  const used = new Set(shapesNow().map(({ frameId }) => frameId));
  for (const { id } of [...all.values()].filter(isFrameElement))
    if (id.startsWith(areaId("")) && !used.has(id)) all.delete(id);
  // Arrows lie in front of the areas, and words in front of all.
  const depth = (element: OpenDrawElement) =>
    isFrameElement(element) ? 1 : isLinearElement(element) ? 2 : isArrowLabel(element, all) ? 3 : 0;
  return [...all.values()].sort((a, b) => depth(a) - depth(b));
}

/** What the agent should hear about its drawing. */
export function adviceOn(elements: readonly OpenDrawElement[]): string {
  const all = new Map(elements.map((element) => [element.id, element]));
  const shapes = elements.filter((element) => isBindableShape(element) && !isArrowLabel(element, all));
  const moved = shapes.filter((shape) => !isOurs(shape)).length;
  const notes = [];
  if (shapes.length > MOST_SHAPES)
    notes.push(
      `It has ${shapes.length} shapes, which is too much to read at one look. Keep the main parts here, at most ${MOST_SHAPES}, and give the details of one part a drawing of its own.`,
    );
  if (moved > 0)
    notes.push(
      `${moved} of its shapes stay where the user put them. When that leaves it untidy, ask the user whether you may arrange all of it again.`,
    );
  return notes.join(" ");
}

const wrapWords = (text: string) => wrapText(text, "hand", SMALL, WIDEST_WORDS);
function sizeOfWords(text: string): { width: number; height: number } {
  const { width, height } = layoutText(wrapWords(text), "hand", SMALL);
  // The font can be drawn a little wider than it is measured.
  return { width: Math.ceil(width) + 6, height: Math.ceil(height) };
}

/** Puts an arrow on its way, which goes from edge to edge, and its words beside it. */
function lead(
  all: Map<string, OpenDrawElement>,
  arrow: OpenDrawLinearElement,
  wanted: readonly Point[],
  text: string,
  place?: Point,
): void {
  const way = straight(wanted);
  const [from, to] = [arrow.startBinding, arrow.endBinding].map((binding) => binding && all.get(binding.elementId));
  if (!from || !to || !isBindableShape(from) || !isBindableShape(to)) return;
  // A diamond and an ellipse do not reach the edge of their box everywhere.
  const tip = (shape: typeof from, edge: Point, before: Point): Point => {
    const length = Math.hypot(edge.x - before.x, edge.y - before.y) || 1;
    const reach = (length + shape.width + shape.height) / length;
    const through = { x: before.x + (edge.x - before.x) * reach, y: before.y + (edge.y - before.y) * reach };
    const far = ({ x, y }: Point) => Math.hypot(x - before.x, y - before.y);
    const { x, y } = outlineIntersections(shape, before, through, 6).sort((a, b) => far(a) - far(b))[0] ?? edge;
    // Exactly in line with the corner before it.
    return { x: before.x === edge.x ? edge.x : x, y: before.y === edge.y ? edge.y : y };
  };
  const start = tip(from, way[0], way[1]);
  const end = tip(to, way[way.length - 1], way[way.length - 2]);
  const points = [start, ...way.slice(1, -1), end];
  const local = points.map(({ x, y }) => ({ x: x - start.x, y: y - start.y }));
  const size = (key: "x" | "y") => Math.max(...points.map((p) => p[key])) - Math.min(...points.map((p) => p[key]));
  all.set(arrow.id, {
    ...arrow,
    ...start,
    width: size("x"),
    height: size("y"),
    points: local,
    elbowed: true,
    roundness: null,
    startBinding: bindingAt(from, start, "orbit"),
    endBinding: bindingAt(to, end, "orbit"),
  } as OpenDrawElement);
  all.delete(labelOf(arrow.id));
  if (text && place)
    all.set(
      labelOf(arrow.id),
      newTextElement({
        id: labelOf(arrow.id),
        ...place,
        text: wrapWords(text),
        textStyle: { fontSize: SMALL, fontFamily: "hand" },
        style: { strokeColor: arrow.strokeColor },
      }),
    );
}

const wayOf = (arrow: OpenDrawLinearElement) => arrow.points.map((point) => scenePointOf(arrow, point));

/** Leads the arrows that are new, or whose shapes changed, around everything else. */
function leadAround(
  all: Map<string, OpenDrawElement>,
  shapes: readonly OpenDrawElement[],
  arrows: readonly OpenDrawLinearElement[],
  touched: ReadonlySet<string>,
  wordsOf: (id: string) => string,
): void {
  const isStale = (arrow: OpenDrawLinearElement) => touched.has(arrow.id) || ends(arrow).some((id) => touched.has(id));
  const lines = arrows.filter((arrow) => !isStale(arrow)).flatMap((arrow) => linesOf(wayOf(arrow)));
  const words = arrows.flatMap((arrow) => (isStale(arrow) ? [] : (all.get(labelOf(arrow.id)) ?? [])));
  for (const arrow of arrows.filter(isStale)) {
    const [from, to] = ends(arrow).map((id) => all.get(id));
    if (!from || !to) continue;
    const way = findWay(from, to, shapes, lines) ?? [middleOf(from), middleOf(to)];
    lines.push(...linesOf(way));
    const text = wordsOf(arrow.id);
    const size = text && sizeOfWords(text);
    const place = size ? spotFor(size, way, [...shapes, ...words], lines) : undefined;
    lead(all, arrow, way, text, place);
    const label = all.get(labelOf(arrow.id));
    if (label) words.push(label);
  }
}

/** Beside a line of the arrow, where the words cover the least. */
function spotFor(
  { width, height }: { width: number; height: number },
  way: readonly Point[],
  boxes: readonly (Point & { width: number; height: number })[],
  lines: ReturnType<typeof linesOf>,
): Point {
  const spots = linesOf(way).flatMap(([a, b]) =>
    [0.5, 0.3, 0.7].flatMap((part) => {
      const at = { x: a.x + (b.x - a.x) * part, y: a.y + (b.y - a.y) * part };
      return a.y === b.y
        ? [at.y - height - 6, at.y + 6].map((y) => ({ x: at.x - width / 2, y }))
        : [at.x + 8, at.x - width - 8].map((x) => ({ x, y: at.y - height / 2 }));
    }),
  );
  const costOf = ({ x, y }: Point) => {
    const own = { x, y, width, height };
    const covered = boxes.filter((box) =>
      crosses(
        [
          { x: box.x, y: box.y },
          { x: box.x + box.width, y: box.y + box.height },
        ],
        own,
      ),
    );
    return covered.length * 3 + lines.filter((line) => crosses(line, own)).length;
  };
  return spots.reduce((best, spot) => (costOf(spot) < costOf(best) ? spot : best));
}

/** The frame of an area goes around its shapes, wherever they are. */
function fitArea(all: Map<string, OpenDrawElement>, id: string): void {
  const inside = [...all.values()].filter(({ frameId }) => frameId === id);
  if (!id.startsWith(areaId("")) || inside.length === 0) return;
  const { x1, y1, x2, y2 } = getCommonBounds(inside);
  const room = 32;
  all.set(id, {
    ...all.get(id)!,
    x: x1 - room,
    y: y1 - room,
    width: x2 - x1 + 2 * room,
    height: y2 - y1 + 2 * room,
  } as OpenDrawElement);
}

/** A new shape that is connected to one that is there comes next to it, at the first free place. Takes it out of `unplaced`. */
function placeBesideKnown(
  all: Map<string, OpenDrawElement>,
  placed: readonly OpenDrawElement[],
  unplaced: Set<string>,
  isDown: boolean,
  touched: ReadonlySet<string>,
  place: (id: string, point: Point) => void,
): void {
  const arrows = [...all.values()].filter(isLinearElement);
  const lines = arrows.filter((arrow) => !touched.has(arrow.id)).flatMap((arrow) => linesOf(wayOf(arrow)));
  const isFree = (box: Box & Point) =>
    !lines.some((line) => crosses(line, box)) &&
    placed.every(({ id }) => {
      const { x, y, width, height } = all.get(id)!;
      const isApart =
        box.x >= x + width + APART / 2 ||
        x >= box.x + box.width + APART / 2 ||
        box.y >= y + height + APART / 2 ||
        y >= box.y + box.height + APART / 2;
      return id === box.id || unplaced.has(id) || isApart;
    });
  // Each one that gets a place can be the neighbor of the next.
  for (let hasMoved = true; hasMoved;) {
    hasMoved = false;
    for (const id of unplaced) {
      const linked = arrows
        .map((arrow) => ends(arrow))
        .find(
          ([from, to]) =>
            from && to && from !== to && ((from === id && !unplaced.has(to)) || (to === id && !unplaced.has(from))),
        );
      if (!linked) continue;
      const isAfter = linked[1] === id;
      const shape = all.get(id)!;
      const known = all.get(isAfter ? linked[0] : linked[1])!;
      const middle = middleOf(known);
      const { width, height } = shape;
      const along = isDown
        ? { x: middle.x - width / 2, y: isAfter ? known.y + known.height + APART : known.y - height - APART }
        : { x: isAfter ? known.x + known.width + APART : known.x - width - APART, y: middle.y - height / 2 };
      const step = (isDown ? width : height) / 2 + APART / 2;
      // To both sides in turn: 0, 1, -1, 2, -2.
      const tries = Array.from({ length: 2 * placed.length + 9 }, (_, i) => Math.ceil(i / 2) * (i % 2 ? 1 : -1) * step);
      const by = tries.find((by) =>
        isFree({ id, width, height, x: along.x + (isDown ? by : 0), y: along.y + (isDown ? 0 : by) }),
      );
      if (by === undefined) continue;
      place(id, { x: Math.round(along.x + (isDown ? by : 0)), y: Math.round(along.y + (isDown ? 0 : by)) });
      unplaced.delete(id);
      hasMoved = true;
    }
  }
}

const middleOf = ({ x, y, width, height }: OpenDrawElement): Point => ({ x: x + width / 2, y: y + height / 2 });

/** The words beside an arrow are a text of their own. */
const isArrowLabel = ({ id }: OpenDrawElement, all: ReadonlyMap<string, OpenDrawElement>) => {
  const owner = id.endsWith("-text") ? all.get(id.slice(0, -"-text".length)) : undefined;
  return owner !== undefined && isLinearElement(owner);
};

/** OpenDraw always writes down what an arrow is tied to, also when that is nothing. */
export function hasLooseArrows(text: string): boolean {
  const { elements = [] } = JSON.parse(text) as { elements?: { type?: string }[] };
  return elements.some(
    (element) => element.type === "arrow" && !("startBinding" in element && "endBinding" in element),
  );
}

/** The font has to be there before words are measured. */
export const loadFont = () => document.fonts.load(fontCss("hand", FONT_SIZE));

/** An agent that writes the file itself leaves the ends of an arrow loose. Those at a shape are tied to it. */
export function tieLooseArrows(elements: readonly OpenDrawElement[]): OpenDrawElement[] {
  return elements.map((element) => {
    if (!isLinearElement(element) || element.type !== "arrow" || element.points.length < 2) return element;
    let arrow: OpenDrawLinearElement = element;
    for (const end of ["start", "end"] as const) {
      if (end === "start" ? arrow.startBinding : arrow.endBinding) continue;
      const tip = scenePointOf(arrow, arrow.points[end === "start" ? 0 : arrow.points.length - 1]);
      // Words can lie on an arrow, and are not what it points at.
      const { binding } = resolveTipBinding(
        arrow,
        end,
        tip,
        elements.filter(({ type }) => type !== "text"),
        1,
      );
      if (binding) arrow = { ...arrow, [end === "start" ? "startBinding" : "endBinding"]: binding };
    }
    return arrow as OpenDrawElement;
  });
}

/** The drawing in words, so that an agent can read it and change a part. */
export function outline(elements: readonly OpenDrawElement[]): string {
  const byId = new Map(elements.map((element) => [element.id, element]));
  const wordsIn = (id: string) => {
    const text =
      elements.find((element) => isBoundText(element) && element.containerId === id) ?? byId.get(labelOf(id));
    return text?.type === "text" ? ` “${text.originalText.replace(/\s+/g, " ")}”` : "";
  };
  const lines = elements.flatMap((element) => {
    if (isBoundText(element) || isArrowLabel(element, byId)) return [];
    const { id, type, x, y, width, height, frameId } = element;
    if (isFrameElement(element)) return [`- area “${element.name}”`];
    if (isLinearElement(element)) {
      const end = (binding: OpenDrawBinding | null) => binding?.elementId ?? "nothing";
      return [`- ${type} ${id}: ${end(element.startBinding)} -> ${end(element.endBinding)}${wordsIn(id)}`];
    }
    const text = element.type === "text" ? ` “${element.originalText.replace(/\s+/g, " ")}”` : wordsIn(id);
    const frame = frameId ? byId.get(frameId) : undefined;
    const area = frame && isFrameElement(frame) ? ` in “${frame.name}”` : "";
    return [
      `- ${type} ${id}${text}${area} at ${[x, y].map(Math.round).join(",")}, ${[width, height].map(Math.round).join("×")}`,
    ];
  });
  return lines.join("\n") || "It is empty.";
}
