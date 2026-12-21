const MINUTE = 60_000;
const UNITS: [limit: number, size: number, unit: string][] = [
  [60 * MINUTE, MINUTE, "m"],
  [24 * 60 * MINUTE, 60 * MINUTE, "h"],
  [7 * 24 * 60 * MINUTE, 24 * 60 * MINUTE, "d"],
  [Number.POSITIVE_INFINITY, 7 * 24 * 60 * MINUTE, "w"],
];

/** How long ago, in the fewest letters, such as "7m" or "2d". */
export function shortAge(time: number, now: number): string {
  const age = Math.max(0, now - time);
  if (age < MINUTE) return "now";
  const [, size, unit] = UNITS.find(([limit]) => age < limit) ?? UNITS[UNITS.length - 1];
  return `${Math.floor(age / size)}${unit}`;
}
