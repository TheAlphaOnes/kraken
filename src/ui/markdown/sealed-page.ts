/** What a page of an agent gets from the app: our colors, and a script that tells its height and the links that the user clicks. */

/** Their names in the page, and our tokens. Keep in step with `add_note` in `app_tools.rs`. */
const COLORS = {
  background: "--bg-root",
  surface: "--bg-raised",
  hover: "--bg-hover",
  text: "--text-primary",
  muted: "--text-secondary",
  faint: "--text-tertiary",
  border: "--border-default",
  accent: "--accent",
  "on-accent": "--text-on-accent",
  "accent-text": "--accent-text",
  good: "--text-success",
  warn: "--text-warning",
  bad: "--text-danger",
  ...Object.fromEntries([1, 2, 3, 4, 5, 6].map((i) => [`chart-${i}`, `--chart-${i}`])),
};

/** A frame inherits none, so it gets the values. */
export function colorsNow(): string {
  const styles = getComputedStyle(document.documentElement);
  const lines = Object.entries(COLORS).map(([name, token]) => `--${name}:${styles.getPropertyValue(token).trim()}`);
  return `:root{${lines.join(";")}}`;
}

const BASE = `
:root { color-scheme: dark; --radius: 8px; --font: -apple-system, BlinkMacSystemFont, "Segoe UI", system-ui, sans-serif; --mono: ui-monospace, Menlo, Consolas, monospace; }
*, ::before, ::after { box-sizing: border-box; }
html { background: none; overflow-x: auto; overflow-y: hidden; }
body { margin: 0; padding: 2px; background: none; color: var(--text); font: 400 14px/1.5 var(--font); -webkit-font-smoothing: antialiased; }
h1, h2, h3 { margin: 0 0 8px; font-size: 15px; font-weight: 600; }
p { margin: 0 0 8px; }
a { color: var(--accent-text); }
code, pre { font-family: var(--mono); font-size: 12px; }
button, input, select, textarea { font: inherit; color: inherit; }
button { padding: 5px 12px; border: 0; border-radius: 6px; background: var(--hover); cursor: pointer; }
input:not([type=range], [type=checkbox], [type=radio], [type=color]), select, textarea { padding: 5px 8px; border: 1px solid var(--border); border-radius: 6px; background: var(--surface); }
input:is([type=checkbox], [type=radio]) { accent-color: var(--accent); }
input[type=range] { appearance: none; -webkit-appearance: none; height: 4px; margin: 10px 0; border-radius: 2px; background: var(--hover); cursor: pointer; }
input[type=range]::-webkit-slider-thumb { appearance: none; -webkit-appearance: none; width: 16px; height: 16px; border-radius: 50%; background: var(--accent-text); }
table { border-collapse: collapse; }
th, td { padding: 6px 16px 6px 0; border-bottom: 1px solid var(--border); text-align: left; }
th { color: var(--muted); font-weight: 600; }
:focus-visible { outline: 2px solid var(--accent-text); outline-offset: 1px; }`;

/** Without animations in the app, nothing in the page moves either. */
const STILL = "*, ::before, ::after { animation: none !important; transition: none !important; }";

/** Runs in the frame. It can only ask, and the app decides. */
const BRIDGE = `(() => {
  // The one way to a server that the policy of the frame does not close in WebKit.
  for (const name of ["RTCPeerConnection", "webkitRTCPeerConnection"]) Object.defineProperty(window, name, { value: undefined });
  const tell = (message) => parent.postMessage(message, "*");
  const measure = () => tell({ kind: "height", height: Math.ceil(document.documentElement.getBoundingClientRect().height) });
  new ResizeObserver(measure).observe(document.documentElement);
  addEventListener("load", measure);
  addEventListener("error", ({ message }) => tell({ kind: "problem", message: String(message) }));
  addEventListener("keydown", ({ key }) => key === "Escape" && tell({ kind: "leave" }));
  addEventListener("click", (event) => {
    const link = event.target.closest?.("a[href]");
    if (!link || link.getAttribute("href").startsWith("#")) return;
    event.preventDefault();
    tell({ kind: "link", address: link.href });
  }, true);
  addEventListener("message", ({ source, data }) => {
    if (source === parent && typeof data?.colors === "string") document.getElementById("kraken-colors").textContent = data.colors;
  });
})();`;

/** The parser puts what the page has of its own head and body into this one. */
export function wholePage(html: string, isStill: boolean): string {
  const own = html.replace(/^\s*<!doctype[^>]*>/i, "");
  return `<!doctype html><meta charset="utf-8"><style id="kraken-colors">${colorsNow()}</style><style>${BASE}${isStill ? STILL : ""}</style><script>${BRIDGE}</script>${own}`;
}
