const COLORS: Readonly<Record<string, string>> = {
  claude: "var(--chart-claude)",
  codex: "var(--chart-codex)",
  opencode: "var(--chart-opencode)",
  sarvam: "var(--chart-sarvam)",
};

/** An agent keeps its color, whatever else is shown. */
export const chartColor = (agent: string): string => COLORS[agent] ?? "var(--text-tertiary)";
