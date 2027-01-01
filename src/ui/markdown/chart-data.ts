/** What an agent writes in a fence of the language `chart`. It is not trusted: what is wrong becomes a sentence. */

const TYPES = ["line", "area", "bar", "row"] as const;

export interface Series {
  name: string;
  /** Null where nothing was measured. */
  values: (number | null)[];
}

export interface Chart {
  /** `row` is a bar that lies, for long names. */
  type: (typeof TYPES)[number];
  title: string;
  unit: string;
  x: string[];
  series: Series[];
  isStacked: boolean;
}

/** More colors cannot be told apart. */
const MOST_SERIES = 6;
const MOST_PLACES = 500;
const MOST_ROWS = 40;

const text = (value: unknown, most: number) =>
  typeof value === "string" || typeof value === "number" ? String(value).slice(0, most) : "";

/** Throws what is wrong, for the user and the agent to read. */
export function readChart(code: string): Chart {
  let found: Record<string, unknown>;
  try {
    found = JSON.parse(code);
  } catch {
    throw new Error("this is not valid JSON.");
  }
  if (typeof found !== "object" || found === null) throw new Error("a chart is an object.");
  const type = TYPES.find((known) => known === found.type);
  if (!type) throw new Error(`“type” is one of ${TYPES.join(", ")}.`);
  const x = Array.isArray(found.x) ? found.x.map((label) => text(label, 80)) : [];
  const most = type === "row" ? MOST_ROWS : MOST_PLACES;
  if (x.length === 0 || x.length > most) throw new Error(`“x” has 1 to ${most} labels.`);
  const list: unknown[] = Array.isArray(found.series) ? found.series : [];
  if (list.length === 0 || list.length > MOST_SERIES) throw new Error(`“series” has 1 to ${MOST_SERIES} entries.`);
  const series = list.map((one, i): Series => {
    const { name, values } = (one ?? {}) as Record<string, unknown>;
    if (!Array.isArray(values) || values.length !== x.length)
      throw new Error(`series ${i + 1} needs one value for each label in “x”.`);
    return {
      name: text(name, 60) || `Series ${i + 1}`,
      values: values.map((value) => (typeof value === "number" && Number.isFinite(value) ? value : null)),
    };
  });
  const isStacked = found.stacked === true && (type === "bar" || type === "row");
  const all = series.flatMap(({ values }) => values).filter((value) => value !== null);
  if (all.length === 0) throw new Error("it has no numbers.");
  if ((isStacked || type === "row") && all.some((value) => value < 0))
    throw new Error("rows and stacked bars take no negative numbers.");
  return { type, title: text(found.title, 200), unit: text(found.unit, 12), x, series, isStacked };
}

const plain = new Intl.NumberFormat("en", { maximumFractionDigits: 2 });
const small = new Intl.NumberFormat("en", { maximumSignificantDigits: 2 });
const compact = new Intl.NumberFormat("en", { notation: "compact", maximumFractionDigits: 1 });

export function formatNumber(value: number, unit: string): string {
  const size = Math.abs(value);
  const number = (size >= 10_000 ? compact : size > 0 && size < 0.01 ? small : plain).format(value);
  if (/^[$€£₹¥]$/.test(unit)) return number.startsWith("-") ? `-${unit}${number.slice(1)}` : unit + number;
  return unit ? `${number}${unit === "%" ? "" : " "}${unit}` : number;
}

/** About four round numbers that hold all of it. Bars begin at 0, and so do lines that are not far from it. */
export function ticksOf(lowest: number, highest: number, needsZero: boolean): number[] {
  const isNear = lowest >= 0 && lowest < highest * 0.6;
  let low = needsZero || isNear ? Math.min(0, lowest) : lowest;
  const high = needsZero ? Math.max(0, highest) : highest;
  if (low === high) low -= Math.abs(high) || 1;
  const rough = (high - low) / 4;
  const power = 10 ** Math.floor(Math.log10(rough));
  const step = ([1, 2, 2.5, 5].find((part) => part * power >= rough) ?? 10) * power;
  const first = Math.floor(low / step + 1e-9);
  const last = Math.ceil(high / step - 1e-9);
  return Array.from({ length: last - first + 1 }, (_, i) => Number(((first + i) * step).toPrecision(12)));
}
