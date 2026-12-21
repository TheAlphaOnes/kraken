import { shallowRef } from "vue";

/**
 * The Catppuccin file icons (MIT, https://github.com/catppuccin/vscode-icons).
 * `associations.json` holds that project's own lists of names, in lower case.
 */
interface Pack {
  icons: Record<string, { body: string }>;
  names: Record<string, string>;
  extensions: Record<string, string>;
}

const pack = shallowRef<Pack | null>(null);
let loading: Promise<void> | null = null;

async function load(): Promise<void> {
  const [{ default: lists }, { default: set }] = await Promise.all([
    import("./associations.json"),
    import("@iconify-json/catppuccin/icons.json"),
  ]);
  pack.value = { ...lists, icons: set.icons };
}

const find = (list: Record<string, string>, key: string): string | undefined =>
  Object.prototype.hasOwnProperty.call(list, key) ? list[key] : undefined;

function fileIcon({ names, extensions }: Pack, name: string): string {
  const exact = find(names, name);
  if (exact) return exact;
  // The longest ending wins, so `a.test.ts` is a test and not only TypeScript.
  for (let dot = name.indexOf("."); dot >= 0; dot = name.indexOf(".", dot + 1)) {
    const icon = find(extensions, name.slice(dot + 1));
    if (icon) return icon;
  }
  return name.startsWith(".env") ? "env" : "file";
}

/** The inside of a 16 by 16 SVG. Empty until the pack is loaded. */
export function iconBody(name: string, folder?: "open" | "closed"): string {
  const loaded = pack.value;
  if (!loaded) {
    loading ??= load().catch((reason) => console.error("Could not load the file icons.", reason));
    return "";
  }
  // All folders look the same, so that the files stand out.
  const icon = folder ? (folder === "open" ? "folder-open" : "folder") : fileIcon(loaded, name.toLowerCase());
  return loaded.icons[icon]?.body ?? "";
}
