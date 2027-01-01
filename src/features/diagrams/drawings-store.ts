import { defineStore, storeToRefs } from "pinia";
import { computed, shallowReactive, shallowRef, watch } from "vue";
import { krakenOf } from "../project/kraken-api";
import { useProjectStore } from "../project/project-store";
import { STOCK_BACKGROUND, drawingText, oldDrawings, parseDrawing, previewOf, type DrawingFile } from "./drawing-file";

export interface Drawing {
  /** The name can change, and is the name of the file. This stays as it is until the next launch. */
  id: string;
  project: string;
  name: string;
  /** Which version of the file we know. Null until it is first saved. */
  version: string | null;
  preview: string | null;
  isEmpty: boolean;
  /** Goes up when the file was changed by something else, such as an agent. */
  reloads: number;
}

const UNTITLED = "Untitled";
const MOVED_KEY = "kraken.diagrams.moved";

/** The drawings of each project, one file each in `.kraken/drawings`. */
export const useDrawingsStore = defineStore("drawings", () => {
  const { openPath, revision } = storeToRefs(useProjectStore());
  const all = shallowReactive(new Map<string, Drawing>());
  const activeIds = shallowReactive(new Map<string, string>());
  /** Those that the right sidebar shows. The center goes to another one. */
  const aside = shallowReactive(new Set<string>());
  const error = shallowRef<string | null>(null);

  const active = computed(() => all.get(activeIds.get(openPath.value ?? "") ?? "") ?? null);
  /** Those of the open project. One that was never drawn in is not in the list. */
  const drawings = computed(() =>
    openPath.value ? drawingsOf(openPath.value).filter(({ version }) => version !== null) : [],
  );

  function drawingsOf(project: string): Drawing[] {
    return [...all.values()]
      .filter((drawing) => drawing.project === project)
      .sort((a, b) => a.name.localeCompare(b.name, undefined, { numeric: true }));
  }

  const filesOf = (project: string) => krakenOf(project, "drawings");
  /** `.kraken/drawings` from the project folder. An agent can open it there. */
  const pathOf = ({ name }: Drawing) => `.kraken/drawings/${name}.opendraw`;

  // One after the other, so that the list is never read halfway through a save.
  let last: Promise<unknown> = Promise.resolve();
  function inOrder(work: () => Promise<void>): Promise<void> {
    const next = last.then(work).catch((reason) => {
      error.value = String(reason);
    });
    last = next;
    return next;
  }

  /** The one that a drawing has after the next launch. */
  const idOf = (project: string, name: string) => `${project}/${name}`;

  function add(project: string, name: string, version: string | null): Drawing {
    const usual = idOf(project, name);
    const id = all.has(usual) ? crypto.randomUUID() : usual;
    const drawing: Drawing = { id, project, name, version, preview: null, isEmpty: true, reloads: 0 };
    all.set(id, drawing);
    return drawing;
  }

  function update(id: string, change: Partial<Drawing>): void {
    const drawing = all.get(id);
    if (drawing) all.set(id, { ...drawing, ...change });
  }

  function freeName(project: string, wanted: string): string {
    return freeOf(new Set(drawingsOf(project).map(({ name }) => name.toLowerCase())), wanted);
  }

  function freeOf(taken: ReadonlySet<string>, wanted: string): string {
    for (let number = 1; ; number++) {
      const name = number === 1 ? wanted : `${wanted} ${number}`;
      if (!taken.has(name.toLowerCase())) return name;
    }
  }

  /** Follows what is on disk. */
  function load(): Promise<void> {
    const project = openPath.value;
    if (!project) return Promise.resolve();
    return inOrder(async () => {
      await moveOldDrawings(project);
      const items = await filesOf(project).list();
      for (const { id, name, version } of drawingsOf(project)) {
        if (version !== null && !items.some((item) => item.name === name)) forget(id);
      }
      for (const { name, version } of items) {
        const known = drawingsOf(project).find((drawing) => drawing.name === name);
        if (known?.version === version) continue;
        const { id } = known ?? add(project, name, version);
        if (known) update(id, { version, reloads: known.reloads + 1 });
        describe(id, (await filesOf(project).read(name)).text);
      }
      // The sidebar had one that is no longer there.
      for (const id of aside) if (id.startsWith(`${project}/`) && !all.has(id)) aside.delete(id);
      keepOneActive(project);
    });
  }

  function describe(id: string, text: string): void {
    try {
      const { elements } = parseDrawing(text);
      update(id, { preview: previewOf(text), isEmpty: elements.length === 0 });
    } catch (reason) {
      error.value = `Could not read “${all.get(id)?.name}”: ${String(reason)}`;
    }
  }

  function keepOneActive(project: string): void {
    const active = activeIds.get(project) ?? "";
    if (all.get(active)?.project === project && !aside.has(active)) return;
    const { id } =
      drawingsOf(project).find(({ id }) => !aside.has(id)) ?? add(project, freeName(project, UNTITLED), null);
    activeIds.set(project, id);
  }

  function forget(id: string): void {
    all.delete(id);
    aside.delete(id);
  }

  function setAside(id: string): void {
    const drawing = all.get(id);
    if (!drawing) return;
    aside.add(id);
    keepOneActive(drawing.project);
  }

  /** From before each project had its own. The first project gets them. The old copies stay. */
  async function moveOldDrawings(project: string): Promise<void> {
    if (localStorage.getItem(MOVED_KEY) !== null) return;
    const taken = new Set((await filesOf(project).list()).map(({ name }) => name.toLowerCase()));
    for (const { name, text } of oldDrawings()) {
      let free = name;
      for (let number = 2; taken.has(free.toLowerCase()); number++) free = `${name} ${number}`;
      taken.add(free.toLowerCase());
      await filesOf(project).write(free, text);
    }
    localStorage.setItem(MOVED_KEY, project);
  }

  /** `isAside` opens it in the right sidebar. */
  function create(isAside = false): void {
    const project = openPath.value;
    if (!project) return;
    const blank = drawingsOf(project).find(({ id, version }) => version === null && !aside.has(id));
    const { id } = blank ?? add(project, freeName(project, UNTITLED), null);
    if (isAside) setAside(id);
    else activeIds.set(project, id);
    // Asked for, so it is also there before something is drawn in it.
    void save(id, drawingText([], "#121212"));
  }

  function open(id: string): void {
    const drawing = all.get(id);
    if (!drawing) return;
    aside.delete(id);
    activeIds.set(drawing.project, id);
  }

  async function read(id: string): Promise<string | null> {
    await last;
    const drawing = all.get(id);
    if (!drawing || drawing.version === null) return null;
    return (await filesOf(drawing.project).read(drawing.name)).text;
  }

  /** `reloads` is the one that the text is based on. */
  function save(id: string, text: string, reloads = 0): Promise<void> {
    return inOrder(async () => {
      const drawing = all.get(id);
      if (!drawing) return; // Deleted meanwhile.
      const files = filesOf(drawing.project);
      const written = drawing.reloads === reloads ? await files.write(drawing.name, text, drawing.version) : null;
      error.value = null;
      if (written?.type === "saved") {
        update(id, { version: written.version });
        describe(id, text);
        return;
      }
      // An agent or Git changed the file at the same time. Both versions stay.
      const copy = freeName(drawing.project, `${drawing.name} copy`);
      const saved = await files.write(copy, text);
      if (saved.type !== "saved") return;
      const { id: copyId } = add(drawing.project, copy, saved.version);
      describe(copyId, text);
      error.value = `“${drawing.name}” was changed by another program. Your version is in “${copy}”.`;
      void load();
    });
  }

  /** Changes a drawing of any project, or makes it. Rejects when that fails, and then nothing has changed. */
  function rewrite(
    project: string,
    wanted: string,
    change: (elements: DrawingFile["elements"]) => Promise<DrawingFile["elements"]>,
  ): Promise<{ name: string; elements: DrawingFile["elements"] }> {
    const work = last.then(async () => {
      const files = filesOf(project);
      const known = await find(project, wanted);
      const before = known && parseDrawing((await files.read(known.name)).text);
      const name = known?.name ?? wanted;
      const elements = await change(before?.elements ?? []);
      const color = before?.appState.viewBackgroundColor ?? STOCK_BACKGROUND;
      const written = await files.write(name, drawingText(elements, color), known?.version);
      if (written.type !== "saved")
        throw new Error(`“${name}” was changed by somebody at the same time. Read it again.`);
      return { name, elements };
    });
    last = work.catch(() => undefined);
    return work;
  }

  const names = async (project: string) => (await filesOf(project).list()).map(({ name }) => name);

  async function elementsOf(project: string, wanted: string): Promise<DrawingFile["elements"]> {
    await last;
    const known = await find(project, wanted);
    if (!known)
      throw new Error(`There is no drawing “${wanted}”. There are: ${(await names(project)).join(", ") || "none"}.`);
    return parseDrawing((await filesOf(project).read(known.name)).text).elements;
  }

  /** The user writes names in many ways. */
  const find = async (project: string, wanted: string) =>
    (await filesOf(project).list()).find(({ name }) => name.toLowerCase() === wanted.toLowerCase());

  function rename(id: string, name: string): Promise<void> {
    return inOrder(async () => {
      const drawing = all.get(id);
      if (!drawing || name === drawing.name) return;
      if (drawing.version !== null) await filesOf(drawing.project).rename(drawing.name, name);
      error.value = null;
      update(id, { name });
    });
  }

  function remove(id: string): Promise<void> {
    return inOrder(async () => {
      const drawing = all.get(id);
      if (!drawing) return;
      if (drawing.version !== null) await filesOf(drawing.project).trash(drawing.name);
      forget(id);
      keepOneActive(drawing.project);
    });
  }

  /** Takes drawings to another project. One whose name is taken there gets a number. Rejects at the first that fails. */
  function moveToProject(ids: string[], project: string): Promise<void> {
    const work = last.then(async () => {
      const taken = new Set((await names(project)).map((name) => name.toLowerCase()));
      for (const id of ids) {
        const drawing = all.get(id);
        if (!drawing || drawing.version === null || drawing.project === project) continue;
        const files = filesOf(drawing.project);
        const name = freeOf(taken, drawing.name);
        const written = await filesOf(project).write(name, (await files.read(drawing.name)).text);
        if (written.type !== "saved") continue;
        await files.trash(drawing.name);
        taken.add(name.toLowerCase());
        aside.delete(id);
        update(id, { project, name, version: written.version });
        keepOneActive(drawing.project);
      }
    });
    last = work.catch(() => undefined);
    return work;
  }

  watch([openPath, revision], load, { immediate: true });

  const inCenter = computed(() => drawings.value.filter(({ id }) => !aside.has(id)));
  /** What to remember of an open drawing until the next launch. */
  function nextId(id: string): string {
    const drawing = all.get(id);
    return drawing ? idOf(drawing.project, drawing.name) : id;
  }

  return {
    drawings,
    inCenter,
    drawingOf: (id: string) => all.get(id) ?? null,
    nextId,
    aside,
    setAside,
    active,
    error,
    load,
    create,
    open,
    read,
    save,
    find,
    names,
    elementsOf,
    rewrite,
    rename,
    remove,
    moveToProject,
    pathOf,
  };
});
