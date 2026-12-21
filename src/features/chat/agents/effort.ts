const LABELS: Readonly<Record<string, string>> = { xhigh: "Extra high" };

/** The agents name their efforts in lower case, such as "low". */
export function effortLabel(effort: string): string {
  return LABELS[effort] ?? effort.charAt(0).toUpperCase() + effort.slice(1);
}
