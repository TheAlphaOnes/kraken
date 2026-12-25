export type BaseTheme = "kraken" | "black";

export interface Theme {
  name: string;
  base: BaseTheme;
  /** Design tokens without the dashes, such as `bg-root`. */
  colors: Readonly<Record<string, string>>;
}

export const BUILT_IN_THEMES: readonly Theme[] = [
  { name: "Kraken", base: "kraken", colors: {} },
  { name: "Black", base: "black", colors: {} },
  ...[
    palette("Sage", {
      bg: "#1f2025", panel: "#292931", raised: "#353840",
      text: "#e7e7e7", muted: "#b0b5ae", faint: "#929891",
      accent: "#a2b47e", accentHover: "#b6c696", onAccent: "#1f2025",
      red: "#e08e85", green: "#a2b47e", yellow: "#dcc48a", blue: "#8fb4c4",
      magenta: "#c0a5c9", cyan: "#8ec2b5", orange: "#d9a57c",
    }),
    palette("Ember", {
      bg: "#08080e", panel: "#181b31", raised: "#24284a",
      text: "#ebe3d3", muted: "#b8b0a8", faint: "#9d989f",
      accent: "#fd5b1f", accentHover: "#ff7a45", onAccent: "#141216",
      red: "#f0787a", green: "#9fbf8a", yellow: "#e5c07a", blue: "#8c9fe0",
      magenta: "#c79bc4", cyan: "#86bdc0", orange: "#f5a070",
    }),
    palette("Fez", {
      bg: "#151413", panel: "#1e1c1b", raised: "#2b2826",
      text: "#f9e8ac", muted: "#bfb38d", faint: "#998f72",
      accent: "#bd3733", accentHover: "#c5403a", accentText: "#ea7a6b", onAccent: "#fdf3cf",
      red: "#f0806f", green: "#a9a94a", yellow: "#e8c66a", blue: "#8fb0b5",
      magenta: "#cf93a0", cyan: "#93b89d", orange: "#dd9560",
      code: { keyword: "#ea7a6b", function: "#e8c66a" },
    }),
    palette("Rosé Pine", {
      bg: "#191724", panel: "#1f1d2e", raised: "#26233a",
      text: "#e0def4", muted: "#908caa", faint: "#6e6a86",
      accent: "#ebbcba", accentHover: "#f0c9c7", onAccent: "#191724",
      red: "#eb6f92", green: "#31748f", yellow: "#f6c177", blue: "#9ccfd8",
      magenta: "#c4a7e7", cyan: "#ebbcba", orange: "#f6c177",
      code: {
        constant: "#c4a7e7",
        string: "#f6c177",
        comment: "#6e6a86",
        keyword: "#31748f",
        parameter: "#908caa",
        function: "#ebbcba",
        punctuation: "#908caa",
        link: "#9ccfd8",
        inserted: "#9ccfd8",
        deleted: "#eb6f92",
        changed: "#f6c177",
      },
    }),
    palette("GitHub", {
      bg: "#1f2428", panel: "#24292e", raised: "#2f363d",
      text: "#d1d5da", muted: "#959da5", faint: "#586069",
      accent: "#79b8ff", accentHover: "#c8e1ff", onAccent: "#24292e",
      red: "#f97583", green: "#34d058", yellow: "#ffea7f", blue: "#2188ff",
      magenta: "#b392f0", cyan: "#39c5cf", orange: "#f0883e",
    }),
    palette("One Dark Pro", {
      bg: "#21252b", panel: "#282c34", raised: "#2c313a",
      text: "#abb2bf", muted: "#7f848e", faint: "#5c6370",
      accent: "#61afef", accentHover: "#7cc0ff", onAccent: "#282c34",
      red: "#e06c75", green: "#98c379", yellow: "#e5c07b", blue: "#61afef",
      magenta: "#c678dd", cyan: "#56b6c2", orange: "#d19a66",
    }),
    palette("Dracula", {
      bg: "#191a21", panel: "#21222c", raised: "#282a36",
      text: "#f8f8f2", muted: "#6272a4", faint: "#6272a4",
      accent: "#bd93f9", accentHover: "#caa9fa", onAccent: "#191a21",
      red: "#ff5555", green: "#50fa7b", yellow: "#f1fa8c", blue: "#bd93f9",
      magenta: "#ff79c6", cyan: "#8be9fd", orange: "#ffb86c",
    }),
    palette("Tokyo Night", {
      bg: "#16161e", panel: "#1a1b26", raised: "#24283b",
      text: "#c0caf5", muted: "#787c99", faint: "#515670",
      accent: "#7aa2f7", accentHover: "#8fb3ff", onAccent: "#16161e",
      red: "#f7768e", green: "#9ece6a", yellow: "#e0af68", blue: "#7aa2f7",
      magenta: "#bb9af7", cyan: "#7dcfff", orange: "#ff9e64",
    }),
    palette("Catppuccin", {
      bg: "#11111b", panel: "#181825", raised: "#1e1e2e",
      text: "#cdd6f4", muted: "#a6adc8", faint: "#6c7086",
      accent: "#cba6f7", accentHover: "#d7bdfa", onAccent: "#1e1e2e",
      red: "#f38ba8", green: "#a6e3a1", yellow: "#f9e2af", blue: "#89b4fa",
      magenta: "#f5c2e7", cyan: "#94e2d5", orange: "#fab387",
    }),
    palette("OpenCode", {
      bg: "#0a0a0a", panel: "#141414", raised: "#1e1e1e",
      text: "#eeeeee", muted: "#b0b0b0", faint: "#808080",
      accent: "#fab283", accentHover: "#ffc09a", onAccent: "#0a0a0a",
      red: "#e06c75", green: "#7fd88f", yellow: "#e5c07b", blue: "#5c9cf5",
      magenta: "#9d7cd8", cyan: "#56b6c2", orange: "#fab283",
    }),
  ],
];

interface Palette {
  bg: string;
  panel: string;
  raised: string;
  text: string;
  muted: string;
  faint: string;
  accent: string;
  accentHover: string;
  /** For an accent that is too dark to read as text. */
  accentText?: string;
  onAccent: string;
  red: string;
  green: string;
  yellow: string;
  blue: string;
  magenta: string;
  cyan: string;
  orange: string;
  /** Syntax colors that differ from the terminal ones. */
  code?: Partial<Record<CodeToken, string>>;
}

type CodeToken =
  | "constant"
  | "string"
  | "comment"
  | "keyword"
  | "parameter"
  | "function"
  | "punctuation"
  | "link"
  | "inserted"
  | "deleted"
  | "changed";

/** A dark theme from its main colors; the rest of the tokens follow from them. */
function palette(name: string, p: Palette): Theme {
  const alpha = (color: string, share: number) =>
    `${color}${Math.round(share * 255).toString(16).padStart(2, "0")}`;
  const code = p.code ?? {};
  return {
    name,
    base: "black",
    colors: {
      "bg-root": p.bg,
      "bg-panel": p.panel,
      "bg-raised": p.raised,
      "bg-hover": alpha(p.text, 0.06),
      "bg-selected": alpha(p.text, 0.12),
      "text-primary": p.text,
      "text-secondary": p.muted,
      "text-tertiary": p.faint,
      "border-default": alpha(p.text, 0.12),
      "border-strong": alpha(p.text, 0.28),
      "focus-ring": p.accent,
      accent: p.accent,
      "accent-hover": p.accentHover,
      "accent-text": p.accentText ?? p.accent,
      "text-on-accent": p.onAccent,
      "text-danger": p.red,
      "text-success": p.green,
      "text-running": p.blue,
      "code-token-constant": code.constant ?? p.orange,
      "code-token-string": code.string ?? p.green,
      "code-token-string-expression": code.string ?? p.green,
      "code-token-comment": code.comment ?? p.faint,
      "code-token-keyword": code.keyword ?? p.magenta,
      "code-token-parameter": code.parameter ?? p.text,
      "code-token-function": code.function ?? p.blue,
      "code-token-punctuation": code.punctuation ?? p.muted,
      "code-token-link": code.link ?? p.cyan,
      "code-token-inserted": code.inserted ?? p.green,
      "code-token-deleted": code.deleted ?? p.red,
      "code-token-changed": code.changed ?? p.yellow,
      "terminal-selection": p.raised,
      "terminal-cursor": p.accent,
      "terminal-black": p.panel,
      "terminal-red": p.red,
      "terminal-green": p.green,
      "terminal-yellow": p.yellow,
      "terminal-blue": p.blue,
      "terminal-magenta": p.magenta,
      "terminal-cyan": p.cyan,
      "terminal-white": p.text,
      "terminal-bright-black": p.faint,
      "terminal-bright-red": p.red,
      "terminal-bright-green": p.green,
      "terminal-bright-yellow": p.yellow,
      "terminal-bright-blue": p.blue,
      "terminal-bright-magenta": p.magenta,
      "terminal-bright-cyan": p.cyan,
      "terminal-bright-white": p.text,
    },
  };
}

const TERMINAL = ["black", "red", "green", "yellow", "blue", "magenta", "cyan", "white"];

/** The terminal and the drawings read these as numbers, so they have no alpha. */
const SOLID = new Set([
  "bg-panel",
  "text-primary",
  "terminal-selection",
  "terminal-cursor",
  ...TERMINAL.map((name) => `terminal-${name}`),
  ...TERMINAL.map((name) => `terminal-bright-${name}`),
]);

const NAMES = new Set([
  ...SOLID,
  ...["bg-root", "bg-raised", "bg-hover", "bg-selected"],
  ...["text-secondary", "text-tertiary", "text-danger", "text-success", "text-running"],
  ...["border-default", "border-strong", "focus-ring", "accent", "accent-hover", "accent-text", "text-on-accent"],
  ...["constant", "string", "string-expression", "comment", "keyword", "parameter", "function"].map(codeToken),
  ...["punctuation", "link", "inserted", "deleted", "changed"].map(codeToken),
]);

function codeToken(name: string): string {
  return `code-token-${name}`;
}

const isObject = (value: unknown): value is Record<string, unknown> =>
  typeof value === "object" && value !== null && !Array.isArray(value);

/** The colors that people change first. The others follow from the base. */
export const MAIN_COLORS = [
  { token: "bg-root", label: "Window" },
  { token: "bg-panel", label: "Panels" },
  { token: "bg-raised", label: "Menus" },
  { token: "text-primary", label: "Text" },
  { token: "text-secondary", label: "Quiet text" },
  { token: "accent", label: "Accent" },
] as const;

export type MainColor = (typeof MAIN_COLORS)[number]["token"];

/** Those that only make sense together with the accent. */
const withAccent = (color: string) => ({
  accent: color,
  "accent-hover": lighter(color),
  "accent-text": color,
  "text-on-accent": readableOn(color),
  "focus-ring": color,
});

/** Changes one color. Null gives back the color of the base. */
export function withColor({ colors, ...theme }: Theme, token: MainColor, color: string | null): Theme {
  const changed = token === "accent" ? Object.keys(withAccent("#000000")) : [token];
  const kept = Object.fromEntries(Object.entries(colors).filter(([name]) => !changed.includes(name)));
  if (color === null) return { ...theme, colors: kept };
  const added = token === "accent" ? withAccent(color) : { [token]: color };
  return { ...theme, colors: { ...kept, ...added } };
}

const channelsOf = (color: string) => [1, 3, 5].map((start) => parseInt(color.slice(start, start + 2), 16));

function lighter(color: string): string {
  const mixed = channelsOf(color).map((channel) => Math.round(channel + (255 - channel) * 0.25));
  return `#${mixed.map((channel) => channel.toString(16).padStart(2, "0")).join("")}`;
}

/** Dark or light text, whichever has the higher contrast (WCAG). */
function readableOn(color: string): string {
  const [red, green, blue] = channelsOf(color).map((channel) => {
    const part = channel / 255;
    return part <= 0.04045 ? part / 12.92 : ((part + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * red + 0.7152 * green + 0.0722 * blue > 0.18 ? "#101014" : "#ffffff";
}

export function writeThemes(themes: readonly Theme[]): string {
  const content = Object.fromEntries(themes.map(({ name, base, colors }) => [name, { base, colors }]));
  return `${JSON.stringify(content, null, 2)}\n`;
}

/** A file with one theme may leave out its name. The name of the file is used then. */
export function parseThemeFile(text: string, fileName: string): Theme[] {
  const content = parseJson(text);
  const isOneTheme = isObject(content) && (isObject(content.colors) || typeof content.base === "string");
  if (!isOneTheme) return themesIn(content);
  return [parseTheme(typeof content.name === "string" ? content.name : fileName, content)];
}

/** Throws an error that tells the user what to correct. */
export function parseThemes(text: string): Theme[] {
  return themesIn(parseJson(text));
}

function parseJson(text: string): unknown {
  try {
    return JSON.parse(text);
  } catch (reason) {
    throw new Error(`The file is not valid JSON. ${reason instanceof Error ? reason.message : ""}`.trim());
  }
}

function themesIn(content: unknown): Theme[] {
  if (!isObject(content)) throw new Error("The file must hold an object with one entry per theme.");
  return Object.entries(content).map(([name, theme]) => parseTheme(name, theme));
}

function parseTheme(name: string, theme: unknown): Theme {
  if (BUILT_IN_THEMES.some((other) => other.name === name)) {
    throw new Error(`“${name}” is a built-in theme. Give yours another name.`);
  }
  if (!isObject(theme)) throw new Error(`The theme “${name}” must be an object.`);
  const { base = "kraken", colors = {} } = theme;
  if (base !== "kraken" && base !== "black") {
    throw new Error(`The base of the theme “${name}” must be “kraken” or “black”.`);
  }
  if (!isObject(colors)) throw new Error(`The colors of the theme “${name}” must be an object.`);
  const valid: Record<string, string> = {};
  for (const [token, value] of Object.entries(colors)) {
    if (!NAMES.has(token)) throw new Error(`“${token}” in the theme “${name}” is not a color of the app.`);
    const pattern = SOLID.has(token) ? /^#[0-9a-f]{6}$/i : /^#[0-9a-f]{6}([0-9a-f]{2})?$/i;
    if (typeof value !== "string" || !pattern.test(value)) {
      const form = SOLID.has(token) ? "#rrggbb" : "#rrggbb or #rrggbbaa";
      throw new Error(`“${token}” in the theme “${name}” must be a color like ${form}.`);
    }
    valid[token] = value;
  }
  // A file can name only the accent. The rest of the base would not fit to it.
  return { name, base, colors: valid.accent ? { ...withAccent(valid.accent), ...valid } : valid };
}
