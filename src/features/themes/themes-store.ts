import { defineStore } from "pinia";
import { computed, shallowRef, watch } from "vue";
import { beforeLeaving } from "../../lib/leaving";
import { useSettingsStore } from "../../lib/settings";
import { paintTheme } from "../../lib/theme";
import { themesApi } from "./api";
import { BUILT_IN_THEMES, parseThemeFile, parseThemes, writeThemes, type Theme } from "./theme-file";

/** Dragging through colors changes a theme many times a second. */
const SAVE_DELAY = 300;
/** The theme of the last launch. The file with all of them is read too late for the first paint. */
const LAST_KEY = "kraken.last-theme";

function lastTheme(): Theme | null {
  try {
    return parseThemes(localStorage.getItem(LAST_KEY) ?? "")[0] ?? null;
  } catch {
    return null; // Only the first moment looks different.
  }
}

export const useThemesStore = defineStore("themes", () => {
  const settings = useSettingsStore();
  /** Those that the user made or loaded. */
  const custom = shallowRef<readonly Theme[]>([]);
  const problem = shallowRef<string | null>(null);
  /** Null once the file is read. */
  const last = shallowRef(lastTheme());
  let timer: number | undefined;

  const themes = computed(() => [...BUILT_IN_THEMES, ...custom.value]);
  const current = computed(
    () => [...themes.value, last.value].find((theme) => theme?.name === settings.theme) ?? BUILT_IN_THEMES[0],
  );
  const isCustom = (theme: Theme) => custom.value.includes(theme);

  async function attempt(action: () => Promise<void>): Promise<void> {
    try {
      await action();
      problem.value = null;
    } catch (reason) {
      problem.value = reason instanceof Error ? reason.message : String(reason);
    }
  }

  const read = () =>
    attempt(async () => {
      const text = await themesApi.read().finally(() => (last.value = null));
      if (timer !== undefined) return; // What is on screen is newer.
      custom.value = text === null ? [] : parseThemes(text);
    });

  function save(): Promise<void> {
    window.clearTimeout(timer);
    timer = undefined;
    return attempt(() => themesApi.write(writeThemes(custom.value)));
  }

  function change(themes: readonly Theme[]): void {
    custom.value = themes;
    window.clearTimeout(timer);
    timer = window.setTimeout(save, SAVE_DELAY);
  }

  /** Paints the chosen theme, and again after each change of it. Call it once. */
  function start(): void {
    watch(
      current,
      (theme) => {
        paintTheme(theme.base, theme.colors);
        localStorage.setItem(LAST_KEY, writeThemes([theme]));
      },
      { immediate: true },
    );
    void read();
    themesApi.onChange(read).catch((reason) => (problem.value = String(reason)));
    beforeLeaving(() => timer !== undefined && save());
  }

  function choose({ name }: Theme): void {
    settings.theme = name;
  }

  /** Makes a theme that starts as a copy of another, and uses it. */
  function create({ base, colors }: Theme): void {
    let name = "My theme";
    for (let number = 2; themes.value.some((other) => other.name === name); number++) name = `My theme ${number}`;
    const theme = { name, base, colors };
    change([...custom.value, theme]);
    choose(theme);
  }

  function update(theme: Theme, next: Theme): void {
    change(custom.value.map((other) => (other === theme ? next : other)));
  }

  /** Returns why the name cannot be used, or null. */
  function rename(theme: Theme, name: string): string | null {
    if (name === theme.name) return null;
    if (!name) return "Give the theme a name.";
    if (themes.value.some((other) => other.name === name)) return `There is already a theme “${name}”.`;
    const isCurrent = theme === current.value;
    update(theme, { ...theme, name });
    if (isCurrent) settings.theme = name;
    return null;
  }

  function remove(theme: Theme): void {
    if (theme === current.value) choose(BUILT_IN_THEMES.find(({ base }) => base === theme.base) ?? BUILT_IN_THEMES[0]);
    change(custom.value.filter((other) => other !== theme));
  }

  /** Asks for a file and adds its themes. One with the same name is replaced. */
  const loadFile = () =>
    attempt(async () => {
      const file = await themesApi.load();
      if (!file) return;
      const added = parseThemeFile(file.text, file.name);
      if (added.length === 0) throw new Error("There is no theme in this file.");
      const kept = custom.value.filter(({ name }) => !added.some((theme) => theme.name === name));
      change([...kept, ...added]);
      choose(added[0]);
    });

  return { themes, current, problem, isCustom, start, choose, create, update, rename, remove, loadFile };
});
