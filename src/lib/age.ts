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

const clock = new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" });
const day = new Intl.DateTimeFormat(undefined, { day: "numeric", month: "short", hour: "numeric", minute: "2-digit" });

/** Such as "2:14 PM", with the day when that was not today. */
export function clockTime(time: number): string {
  const isToday = new Date(time).toDateString() === new Date().toDateString();
  return (isToday ? clock : day).format(time);
}

export function formatDuration(seconds: number): string {
  const minutes = Math.floor(seconds / 60);
  return minutes > 0 ? `${minutes}m ${seconds % 60}s` : `${seconds}s`;
}
