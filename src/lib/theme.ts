import { readonly, shallowRef } from "vue";

const revision = shallowRef(0);

/** Goes up after each change of theme, for what cannot use CSS variables. */
export const themeRevision = readonly(revision);

let painted: string[] = [];

/** Puts a theme on the page. `tokens.css` holds the colors of each base. */
export function paintTheme(base: string, colors: Readonly<Record<string, string>>): void {
  const { dataset, style } = document.documentElement;
  painted.forEach((token) => style.removeProperty(token));
  dataset.theme = base;
  painted = Object.entries(colors).map(([token, color]) => {
    style.setProperty(`--${token}`, color);
    return `--${token}`;
  });
  revision.value++;
}
