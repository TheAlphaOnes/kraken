import { shallowRef } from "vue";

export interface FileIcon {
  /** Missing when it is 24 by 24. */
  box?: string;
  body: string;
}

/**
 * The Symbols icons by Miguel Solorio (MIT, https://github.com/miguelsolorio/vscode-symbols),
 * with softer colors of one brightness, so that no file is louder than its name.
 * `names` and `extensions` are in lower case.
 */
interface Pack {
  icons: Record<string, FileIcon>;
  names: Record<string, string>;
  extensions: Record<string, string>;
}

const pack = shallowRef<Pack | null>(null);
let loading: Promise<void> | null = null;

async function load(): Promise<void> {
  pack.value = (await import("./symbols.json")).default;
}

const find = (list: Record<string, string>, key: string): string | undefined =>
  Object.prototype.hasOwnProperty.call(list, key) ? list[key] : undefined;

function iconName({ names, extensions }: Pack, name: string): string {
  const exact = find(names, name);
  if (exact) return exact;
  // The longest ending wins, so `a.test.ts` is a test and not only TypeScript.
  for (let dot = name.indexOf("."); dot >= 0; dot = name.indexOf(".", dot + 1)) {
    const icon = find(extensions, name.slice(dot + 1));
    if (icon) return icon;
  }
  return name.startsWith(".env") ? "gear" : "document";
}

/** Nothing until the pack is loaded. */
export function fileIcon(name: string): FileIcon | undefined {
  const loaded = pack.value;
  if (!loaded) {
    loading ??= load().catch((reason) => console.error("Could not load the file icons.", reason));
    return undefined;
  }
  return loaded.icons[iconName(loaded, name.toLowerCase())];
}
