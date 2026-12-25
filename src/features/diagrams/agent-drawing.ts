import {
  COLOR_PALETTE,
  bindingAt,
  boundTipsPatch,
  containerSizeForText,
  fontCss,
  getCommonBounds,
  isBindableShape,
  isBoundText,
  isLinearElement,
  isTextContainer,
  layoutBoundText,
  layoutText,
  measureTextWidth,
  newElement,
  newLinearElement,
  newTextElement,
  resolveTipBinding,
  scenePointOf,
  wrapText,
  type OpenDrawBinding,
  type OpenDrawElement,
  type OpenDrawLinearElement,
  type Point,
} from "@opendrawjs/core";
import { arrange, type Box } from "./arrange";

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
  x?: number;
  y?: number;
  width?: number;
  height?: number;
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
const APART = 80;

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
    for (const key of ["x", "y", "width", "height"] as const)
      if (shape[key] !== undefined && !Number.isFinite(shape[key]))
        throw new Error(`${key} of “${shape.id}” is no number.`);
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

export function changeDrawing(before: readonly OpenDrawElement[], wish: DrawingWish): OpenDrawElement[] {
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
      x: wished.x ?? known?.x ?? 0,
      y: wished.y ?? known?.y ?? 0,
      width: wished.width ?? size.width,
      height: wished.height ?? size.height,
    };
    if (!known && (wished.x === undefined || wished.y === undefined)) unplaced.add(wished.id);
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
      roundness: "round",
      startArrowhead: heads === "both" ? "arrow" : null,
      endArrowhead: heads === "none" ? null : "arrow",
    }) as OpenDrawLinearElement;
    const middle = (elementId: string): OpenDrawBinding => ({ elementId, fixedPoint: [0.5001, 0.5001], mode: "orbit" });
    all.delete(id); // Goes in front of the shapes.
    all.set(id, { ...arrow, startBinding: middle(wished.from), endBinding: middle(wished.to) } as OpenDrawElement);
    touched.add(id);
    if (wished.text !== undefined) labels.set(id, wished.text);
  }

  // Places
  const isDown = wish.direction !== "right";
  const placed = [...all.values()].filter((element) => isBindableShape(element) && !isArrowLabel(element, all));
  if (!wish.arrange) placeBesideKnown(all, placed, unplaced, isDown);
  const wanted = wish.arrange ? placed : placed.filter(({ id }) => unplaced.has(id));
  const bends = new Map<string, Point[]>();
  if (wanted.length > 0) {
    const inside = new Set(wanted.map(({ id }) => id));
    const links = [...all.values()].filter(isLinearElement).flatMap((arrow) => {
      const [from, to] = ends(arrow);
      return from && to && from !== to && inside.has(from) && inside.has(to) ? [{ id: arrow.id, from, to }] : [];
    });
    const widest = Math.max(
      0,
      ...[...labels.values()].map((text) => measureTextWidth(fontCss("hand", FONT_SIZE), text)),
    );
    const boxes: Box[] = wanted.map(({ id, width, height }) => ({ id, width, height }));
    const plan = arrange(boxes, links, isDown, isDown ? 90 : Math.max(100, widest + 60));
    const rest = placed.filter(({ id }) => !inside.has(id));
    const { x1, y2 } = getCommonBounds(rest);
    const shift = rest.length > 0 ? { x: x1, y: y2 + APART } : { x: 0, y: 0 };
    for (const { id } of wanted) {
      const { x, y } = plan.places.get(id)!;
      all.set(id, { ...all.get(id)!, x: x + shift.x, y: y + shift.y });
      touched.add(id);
    }
    for (const [id, points] of plan.bends)
      bends.set(
        id,
        points.map(({ x, y }) => ({ x: x + shift.x, y: y + shift.y })),
      );
  }

  // Words in their shapes, which can grow
  for (const text of [...all.values()]) {
    if (!isBoundText(text)) continue;
    const container = all.get(text.containerId);
    if (!container || !isTextContainer(container) || !touched.has(container.id)) continue;
    const layout = layoutBoundText(text, container);
    all.set(text.id, { ...text, ...layout.text });
    if (layout.container) all.set(container.id, { ...container, ...layout.container } as OpenDrawElement);
  }

  // Arrows follow their shapes
  const together = new Map<string, string[]>();
  for (const arrow of [...all.values()].filter(isLinearElement)) {
    const key = ends(arrow).sort().join(" ");
    together.set(key, [...(together.get(key) ?? []), arrow.id]);
  }
  for (const arrow of [...all.values()].filter(isLinearElement)) {
    if (!touched.has(arrow.id) && !ends(arrow).some((id) => touched.has(id))) continue;
    const { startBinding, endBinding } = arrow;
    const from = startBinding && all.get(startBinding.elementId);
    const to = endBinding && all.get(endBinding.elementId);
    let next = arrow;
    if (from && to && isBindableShape(from) && isBindableShape(to) && (touched.has(arrow.id) || bends.has(arrow.id))) {
      const same = together.get(ends(arrow).sort().join(" ")) ?? [];
      next = lead(arrow, from, to, bends.get(arrow.id) ?? [], same.indexOf(arrow.id) - (same.length - 1) / 2);
    }
    const patch = boundTipsPatch(next, all);
    next = atOrigin({ ...next, ...patch } as OpenDrawLinearElement);
    all.set(arrow.id, next as OpenDrawElement);
    const old = all.get(labelOf(arrow.id));
    const text = labels.get(arrow.id) ?? (old?.type === "text" ? old.originalText : "");
    all.delete(labelOf(arrow.id));
    if (text) all.set(labelOf(arrow.id), labelAt(next, text));
  }
  return [...all.values()];
}

/** A new shape that is connected to one that is there comes next to it, at the first free place. Takes it out of `unplaced`. */
function placeBesideKnown(
  all: Map<string, OpenDrawElement>,
  placed: readonly OpenDrawElement[],
  unplaced: Set<string>,
  isDown: boolean,
): void {
  const arrows = [...all.values()].filter(isLinearElement);
  const isFree = (box: Box & Point) =>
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
      all.set(id, { ...shape, x: along.x + (isDown ? by : 0), y: along.y + (isDown ? 0 : by) });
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

/** From one shape to another one. `lane` keeps several between the same two apart. */
function lead(
  arrow: OpenDrawLinearElement,
  from: Parameters<typeof bindingAt>[0],
  to: Parameters<typeof bindingAt>[0],
  bends: Point[],
  lane: number,
): OpenDrawLinearElement {
  let [a, b] = [middleOf(from), middleOf(to)];
  if (from.id === to.id) {
    // Out at the right side, and back in from above.
    const { x, y, width, height } = from;
    a = { x: x + width, y: y + height / 2 };
    b = { x: x + width / 2, y };
    bends = [{ x: x + width + 50, y: y - 40 }];
  } else if (lane !== 0) {
    const isUpright = Math.abs(b.y - a.y) > Math.abs(b.x - a.x);
    const room = isUpright ? Math.min(from.width, to.width) : Math.min(from.height, to.height);
    const by = lane * Math.min(48, room / 3);
    const move = ({ x, y }: Point) => (isUpright ? { x: x + by, y } : { x, y: y + by });
    [a, b, bends] = [move(a), move(b), bends.map(move)];
  }
  const points = [a, ...bends, b].map(({ x, y }) => ({ x: x - a.x, y: y - a.y }));
  return {
    ...arrow,
    x: a.x,
    y: a.y,
    points,
    roundness: bends.length > 0 ? "round" : arrow.roundness,
    startBinding: bindingAt(from, a, "orbit"),
    endBinding: bindingAt(to, b, "orbit"),
  };
}

/** The first point is the place of a line. */
function atOrigin(arrow: OpenDrawLinearElement): OpenDrawLinearElement {
  const { x, y } = arrow.points[0];
  return {
    ...arrow,
    x: arrow.x + x,
    y: arrow.y + y,
    points: arrow.points.map((point) => ({ x: point.x - x, y: point.y - y })),
  };
}

function labelAt(arrow: OpenDrawLinearElement, text: string): OpenDrawElement {
  const half = Math.floor((arrow.points.length - 1) / 2);
  const [a, b] = [arrow.points[half], arrow.points[half + 1] ?? arrow.points[half]].map((point) =>
    scenePointOf(arrow, point),
  );
  const { width, height } = layoutText(text, "hand", FONT_SIZE);
  const isFlat = Math.abs(b.x - a.x) > Math.abs(b.y - a.y);
  const middle = { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
  const place = isFlat
    ? { x: middle.x - width / 2, y: middle.y - height - 8 }
    : { x: middle.x + 10, y: middle.y - height / 2 };
  return newTextElement({ id: labelOf(arrow.id), ...place, text, style: { strokeColor: arrow.strokeColor } });
}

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
    const { id, type, x, y, width, height } = element;
    if (isLinearElement(element)) {
      const end = (binding: OpenDrawBinding | null) => binding?.elementId ?? "nothing";
      return [`- ${type} ${id}: ${end(element.startBinding)} -> ${end(element.endBinding)}${wordsIn(id)}`];
    }
    const text = element.type === "text" ? ` “${element.originalText.replace(/\s+/g, " ")}”` : wordsIn(id);
    return [
      `- ${type} ${id}${text} at ${[x, y].map(Math.round).join(",")}, ${[width, height].map(Math.round).join("×")}`,
    ];
  });
  return lines.join("\n") || "It is empty.";
}
