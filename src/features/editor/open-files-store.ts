import { defineStore, storeToRefs } from "pinia";
import { computed, shallowReactive, shallowRef, watch } from "vue";
import { Text, type ChangeSpec, type EditorState, type StateEffect } from "@codemirror/state";
import { beforeLeaving } from "../../lib/leaving";
import { readValue, writeValue } from "../../lib/local-store";
import { filesOf } from "../project/api";
import { mediaKind } from "./media-kind";
import { baseName, parentFolder, useProjectStore } from "../project/project-store";

export interface OpenFile {
  project: string;
  path: string;
  /** The text now, and the text on disk as far as we know. */
  doc: Text;
  saved: Text;
  /** Which version of the file `saved` is. */
  version: string | null;
  lineBreak: "\n" | "\r\n";
  /** The disk and the unsaved changes disagree, or the file is gone. */
  issue: "changed" | "missing" | null;
  /** Cursor, undo history and folds. Made when the file is first shown. */
  state: EditorState | null;
  scroll: StateEffect<unknown> | null;
  /** Only of a picture, a film or a sound, which have no text. */
  size?: number;
}

/** Lines count from 1, columns from 0. */
export interface Target {
  path: string;
  line: number;
  column: number;
  length: number;
}

/** What is kept between launches, with the changes nobody saved yet. */
interface Session {
  paths: string[];
  active: string | null;
  drafts: Record<string, { text: string; version: string | null }>;
}

const STORE_DELAY = 400;

const sessionKey = (project: string) => `editor:${project}`;

export const isDirty = ({ doc, saved }: OpenFile): boolean => !doc.eq(saved);
const toText = (text: string): Text => Text.of(text.split(/\r\n?|\n/));
const toString = ({ doc, lineBreak }: OpenFile): string => doc.sliceString(0, doc.length, lineBreak);

async function read(project: string, path: string): Promise<OpenFile> {
  if (mediaKind(path)) {
    const { version, size } = await filesOf(project).media(path);
    const empty = {
      doc: Text.empty,
      saved: Text.empty,
      lineBreak: "\n",
      issue: null,
      state: null,
      scroll: null,
    } as const;
    return shallowReactive<OpenFile>({ project, path, version, size, ...empty });
  }
  const { text, version } = await filesOf(project).read(path);
  const doc = toText(text);
  return shallowReactive<OpenFile>({
    project,
    path,
    doc,
    saved: doc,
    version,
    lineBreak: text.includes("\r\n") ? "\r\n" : "\n",
    issue: null,
    state: null,
    scroll: null,
  });
}

/** The smallest single change, so the cursor stays where it is. */
function difference(from: Text, to: Text): ChangeSpec {
  const before = from.toString();
  const after = to.toString();
  const shortest = Math.min(before.length, after.length);
  let start = 0;
  while (start < shortest && before[start] === after[start]) start++;
  let end = 0;
  while (end < shortest - start && before[before.length - 1 - end] === after[after.length - 1 - end]) end++;
  return { from: start, to: before.length - end, insert: after.slice(start, after.length - end) };
}

function takeFromDisk(file: OpenFile, disk: OpenFile): void {
  const { doc, version, lineBreak, size } = disk;
  if (file.state) file.state = file.state.update({ changes: difference(file.doc, doc) }).state;
  Object.assign(file, { doc, saved: doc, version, lineBreak, size, issue: null });
}

/** The files in the tabs of the editor. */
export const useOpenFilesStore = defineStore("openFiles", () => {
  const { folder: place, revision } = storeToRefs(useProjectStore());

  const files = shallowReactive(new Map<string, OpenFile>());
  const activePath = shallowRef<string | null>(null);
  /** The files that the right sidebar shows, with their whole path. They are no tabs of the center. */
  const aside = shallowReactive(new Set<string>());
  const wholePath = (path: string) => `${folder}/${path}`;
  const isAside = (path: string) => aside.has(wholePath(path));
  const error = shallowRef<string | null>(null);
  /** A file with unsaved changes that waits for a yes before it closes. */
  const pendingClose = shallowRef<string | null>(null);
  /** Where to go in a file, once it is shown. */
  const target = shallowRef<Target | null>(null);
  /** The project of these files. */
  let folder: string | null = null;
  let timer: number | undefined;

  const active = computed(() => (activePath.value ? files.get(activePath.value) : undefined));

  /** The open files, as the lists of them show them. */
  const tabs = computed(() => {
    const list = [...files.values()].filter(({ path }) => !isAside(path));
    const names = list.map(({ path }) => baseName(path));
    return list.map((file, i) => ({
      path: file.path,
      title: names[i],
      // Two files with one name need their folder to tell them apart.
      folder: names.filter((name) => name === names[i]).length > 1 ? parentFolder(file.path) : undefined,
      isUnsaved: isDirty(file),
    }));
  });

  async function attempt(action: () => Promise<void>): Promise<void> {
    error.value = null;
    try {
      await action();
    } catch (reason) {
      error.value = String(reason);
    }
  }

  function open(path: string, place?: Omit<Target, "path">): Promise<void> {
    return attempt(async () => {
      if (!(await load(path))) return;
      target.value = place ? { path, ...place } : null;
      activate(path);
    });
  }

  /** False when another project was opened meanwhile. */
  async function load(path: string): Promise<boolean> {
    const root = folder;
    if (!root) return false;
    if (files.has(path)) return true;
    const file = await read(root, path);
    if (root !== folder) return false;
    if (!files.has(path)) files.set(path, file);
    return true;
  }

  /** Shows a file in the right sidebar. */
  function openAside(path: string, place?: Omit<Target, "path">): Promise<void> {
    return attempt(async () => {
      if (!(await load(path))) return;
      if (activePath.value === path) activePath.value = nextTo(path);
      aside.add(wholePath(path));
      target.value = place ? { path, ...place } : null;
      storeSoon();
    });
  }

  /** What nobody saved yet stays, as a tab of the center. */
  function closeAside(path: string): void {
    const file = files.get(path);
    if (!file || !isDirty(file)) return close(path);
    aside.delete(wholePath(path));
    activePath.value ??= path;
  }

  /** The tab that takes the place of another. */
  function nextTo(path: string): string | null {
    const paths = [...files.keys()];
    const index = paths.indexOf(path);
    const isFree = (other: string) => other !== path && !isAside(other);
    return paths.slice(index).find(isFree) ?? paths.slice(0, index).reverse().find(isFree) ?? null;
  }

  function activate(path: string): void {
    aside.delete(wholePath(path));
    activePath.value = path;
    storeSoon();
  }

  function save(path: string, overwrite = false): Promise<void> {
    return attempt(async () => {
      const file = files.get(path);
      if (!file || mediaKind(path)) return; // It would be written over with nothing.
      const { doc } = file;
      const expected = overwrite || file.issue === "missing" ? null : file.version;
      const written = await filesOf(file.project).write(path, toString(file), expected);
      if (written.type === "changed") {
        await refreshFile(file);
        return;
      }
      Object.assign(file, { saved: doc, version: written.version, issue: null });
      storeSoon();
    });
  }

  /** Checks or clears a task of a Markdown file. The line counts from 0. */
  function toggleTask(path: string, index: number): void {
    const file = files.get(path);
    if (!file || index >= file.doc.lines) return;
    const { from, text } = file.doc.line(index + 1);
    const box = /^[\s>]*(?:[-*+]|\d+[.)])\s+\[([ xX])\]/.exec(text);
    if (!box) return;
    const end = from + box[0].length - 1;
    const changes = { from: end - 1, to: end, insert: box[1] === " " ? "x" : " " };
    if (file.state) {
      file.state = file.state.update({ changes }).state;
      file.doc = file.state.doc;
    } else file.doc = file.doc.replace(changes.from, changes.to, Text.of([changes.insert]));
    storeSoon();
  }

  function requestClose(path: string): void {
    const file = files.get(path);
    if (file && isDirty(file)) pendingClose.value = path;
    else close(path);
  }

  function close(path: string): void {
    pendingClose.value = null;
    aside.delete(wholePath(path));
    if (!files.has(path)) return;
    if (activePath.value === path) activePath.value = nextTo(path);
    files.delete(path);
    storeSoon();
  }

  // Changes on disk

  async function refreshFile(file: OpenFile): Promise<void> {
    let disk: OpenFile;
    try {
      disk = await read(file.project, file.path);
    } catch {
      // Deleted or no longer readable. The text stays here, and can be saved again.
      file.issue = "missing";
      return;
    }
    if (disk.version === file.version) {
      if (file.issue === "missing") file.issue = null;
    } else if (!isDirty(file) || disk.doc.eq(file.doc)) takeFromDisk(file, disk);
    else if (disk.doc.eq(file.saved)) file.version = disk.version;
    else file.issue = "changed";
  }

  function reload(path: string): Promise<void> {
    return attempt(async () => {
      const file = files.get(path);
      if (file) takeFromDisk(file, await read(file.project, path));
      storeSoon();
    });
  }

  /** Follows a file, or a folder with open files in it. */
  function handleRename(from: string, to: string): void {
    const moved = (path: string) =>
      path === from || path.startsWith(`${from}/`) ? to + path.slice(from.length) : path;
    const entries = [...files.values()];
    files.clear();
    for (const file of entries) {
      const path = moved(file.path);
      // A new ending can mean another language, so the state is made again.
      const isOther = mediaKind(path) !== mediaKind(file.path);
      if (path !== file.path) {
        if (aside.delete(wholePath(file.path))) aside.add(wholePath(path));
        Object.assign(file, { path, state: null, issue: null });
      }
      if (!isOther) files.set(path, file);
      // Now text, or no text any more. It is read again.
      else if (activePath.value === from) void open(path);
    }
    if (activePath.value) activePath.value = moved(activePath.value);
    if (activePath.value && !files.has(activePath.value)) activePath.value = firstTab();
    storeSoon();
  }

  const firstTab = () => [...files.keys()].find((path) => !isAside(path)) ?? null;

  function handleRemoval(removed: string): void {
    for (const [path, file] of [...files]) {
      if (path !== removed && !path.startsWith(`${removed}/`)) continue;
      if (isDirty(file)) file.issue = "missing";
      else close(path);
    }
  }

  watch(revision, () => {
    for (const file of files.values()) void refreshFile(file);
  });

  // Between launches

  function storeSoon(): void {
    window.clearTimeout(timer);
    timer = window.setTimeout(() => void storeSession(), STORE_DELAY);
  }

  async function storeSession(): Promise<void> {
    window.clearTimeout(timer);
    if (!folder) return;
    const session: Session = { paths: [...files.keys()], active: activePath.value, drafts: {} };
    for (const file of files.values()) {
      if (isDirty(file)) session.drafts[file.path] = { text: toString(file), version: file.version };
    }
    try {
      await writeValue(sessionKey(folder), session);
    } catch (reason) {
      error.value = `Could not keep the unsaved changes: ${String(reason)}`;
    }
  }

  async function restoreSession(): Promise<void> {
    const root = folder;
    if (!root) return;
    const session = await readValue<Session>(sessionKey(root));
    if (!session) return;
    const restored = await Promise.all(
      session.paths.map(async (path) => {
        const draft = session.drafts[path];
        const file = await read(root, path).catch(() => null);
        if (!draft) return file; // A file that is gone needs no tab.
        const doc = toText(draft.text);
        if (file) {
          return Object.assign(file, { doc, issue: file.version === draft.version ? null : "changed" });
        }
        return shallowReactive<OpenFile>({
          project: root,
          path,
          doc,
          saved: Text.empty,
          version: null,
          lineBreak: draft.text.includes("\r\n") ? "\r\n" : "\n",
          issue: "missing",
          state: null,
          scroll: null,
        });
      }),
    );
    if (root !== folder) return;
    for (const file of restored) {
      if (file && !files.has(file.path)) files.set(file.path, file);
    }
    const { active } = session;
    activePath.value ??= active && files.has(active) && !isAside(active) ? active : firstTab();
  }

  watch(
    place,
    (path) => {
      void storeSession();
      files.clear();
      activePath.value = null;
      pendingClose.value = null;
      folder = path;
      void attempt(restoreSession);
    },
    { immediate: true },
  );
  beforeLeaving(storeSession);

  return {
    files: computed(() => [...files.values()]),
    tabs,
    fileOf: (path: string) => files.get(path),
    aside,
    openAside,
    closeAside,
    active,
    activePath,
    error,
    pendingClose,
    target,
    toggleTask,
    open,
    activate,
    save,
    reload,
    requestClose,
    close,
    handleRename,
    handleRemoval,
    /** The view calls this after each change of the text. */
    storeSoon,
  };
});
