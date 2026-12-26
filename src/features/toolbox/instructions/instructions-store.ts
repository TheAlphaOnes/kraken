import { computed, reactive, ref, shallowRef, watch } from "vue";
import { defineStore, storeToRefs } from "pinia";
import { filesOf } from "../../project/api";
import { useProjectStore } from "../../project/project-store";

export const AGENTS = "AGENTS.md";
export const CLAUDE = "CLAUDE.md";
export type FileName = typeof AGENTS | typeof CLAUDE;

/** A text that the user puts into any project. */
export interface Template {
  id: string;
  name: string;
  text: string;
}

export interface InstructionFile {
  text: string;
  version: string;
}

/** Claude reads only its own file, and this line brings the other one in. */
const INCLUDE = "@AGENTS.md\n";
const includes = (text: string) => /(^|\s)@(\.\/)?AGENTS\.md\b/.test(text);

const TEMPLATES_KEY = "kraken.instruction-templates";

/** The first one is there from the start, and is the user's to change or delete. */
const STARTER: Template = {
  id: "starter",
  name: "Starter",
  text: `# Project name

What this project is, and who it is for.

## Commands

- \`command\`: start the app
- \`command\`: run the tests
- \`command\`: check types and style

## Structure

- \`src/\`: what is where, and what belongs together

## Rules

- Write the least code that solves the problem.
- Look for something that exists before you add something new.
- Ask before you add a dependency.
- Never put keys or passwords into a file.

## Before you say it is done

- The tests pass.
- Say what you did not check.
`,
};

function loadTemplates(): Template[] {
  const saved = localStorage.getItem(TEMPLATES_KEY);
  if (saved === null) return [{ ...STARTER }];
  try {
    const all: unknown = JSON.parse(saved);
    if (!Array.isArray(all)) return [];
    return all.filter((one) => [one?.id, one?.name, one?.text].every((text) => typeof text === "string"));
  } catch {
    return [];
  }
}

const textOf = (reason: unknown) => (reason instanceof Error ? reason.message : String(reason));

/** `AGENTS.md` and `CLAUDE.md` of the open project, and the templates for all projects. */
export const useInstructionsStore = defineStore("instructions", () => {
  const { openPath } = storeToRefs(useProjectStore());
  const templates = ref(loadTemplates());
  watch(templates, (templates) => localStorage.setItem(TEMPLATES_KEY, JSON.stringify(templates)), { deep: true });

  /** Null when it is not there. */
  const files = shallowRef<Record<FileName, InstructionFile | null>>({ [AGENTS]: null, [CLAUDE]: null });
  /** The project that `files` is of. */
  const loadedFor = shallowRef<string | null>(null);
  const problem = shallowRef("");
  const isBusy = shallowRef(false);
  /** A template that would replace files, until the user answers. */
  const replacing = shallowRef<{ template: Template; names: FileName[] } | null>(null);
  /** What the user wrote and did not save, by project and file. `version` is null for a new file. */
  const drafts = reactive(new Map<string, { text: string; version: string | null }>());

  async function read(project: string) {
    const there = new Set((await filesOf(project).entries("")).map(({ name }) => name));
    const one = (name: FileName) => (there.has(name) ? filesOf(project).read(name) : null);
    const [agents, claude] = await Promise.all([one(AGENTS), one(CLAUDE)]);
    return { [AGENTS]: agents, [CLAUDE]: claude };
  }

  async function load(): Promise<void> {
    const project = openPath.value;
    if (!project) return void (loadedFor.value = null);
    try {
      const now = await read(project);
      if (project !== openPath.value) return;
      files.value = now;
      loadedFor.value = project;
    } catch (reason) {
      if (project === openPath.value) problem.value = textOf(reason);
    }
  }

  /** One change at a time. False when it failed. */
  async function change(action: (project: string) => Promise<void>): Promise<boolean> {
    const project = openPath.value;
    if (!project || isBusy.value) return false;
    isBusy.value = true;
    problem.value = "";
    let failure = "";
    try {
      await action(project);
    } catch (reason) {
      failure = textOf(reason);
    }
    await load();
    if (failure) problem.value = failure;
    isBusy.value = false;
    return !failure;
  }

  /** Never over a file that somebody else made in the meantime. */
  async function make(project: string, name: FileName, text: string): Promise<void> {
    await filesOf(project).create(name, false);
    await filesOf(project).write(name, text, null);
  }

  /** `CLAUDE.md` already brings in the text of `AGENTS.md`. */
  const isShared = computed(() => includes(files.value[CLAUDE]?.text ?? ""));

  /** Puts a template into the project. Asks first when a text would be lost. */
  function use(template: Template, mayReplace = false): Promise<boolean> {
    const { text } = template;
    return change(async (project) => {
      const now = await read(project);
      const isAlone = !now[CLAUDE] || includes(now[CLAUDE].text);
      const old: FileName[] = [];
      // First, because one of the two can be a link to the other.
      if (!isAlone) old.push(CLAUDE);
      if (now[AGENTS] && now[AGENTS].text !== text) old.push(AGENTS);
      const lost = old.filter((name) => now[name]?.text.trim());
      if (lost.length > 0 && !mayReplace) return void (replacing.value = { template, names: lost });
      for (const name of old) await filesOf(project).trash(name);
      if (!now[AGENTS] || old.includes(AGENTS)) await make(project, AGENTS, text);
      if (!now[CLAUDE] || old.includes(CLAUDE)) await make(project, CLAUDE, INCLUDE);
    });
  }

  /** Lets every agent read the instructions that only one of them has. Their text stays as it is. */
  function share(): Promise<boolean> {
    return change(async (project) => {
      const now = await read(project);
      const claude = now[CLAUDE];
      if (now[AGENTS] && !claude) await make(project, CLAUDE, INCLUDE);
      else if (claude && !now[AGENTS]) {
        await make(project, AGENTS, claude.text);
        await filesOf(project).trash(CLAUDE);
        await make(project, CLAUDE, INCLUDE);
      }
    });
  }

  const keyOf = (name: FileName) => `${openPath.value}\n${name}`;
  const draft = (name: FileName) => drafts.get(keyOf(name));
  const discard = (name: FileName) => drafts.delete(keyOf(name));

  function write(name: FileName, text: string): void {
    const file = files.value[name];
    const version = draft(name)?.version ?? file?.version ?? null;
    if (text === (file?.text ?? "") && version === (file?.version ?? null)) drafts.delete(keyOf(name));
    else drafts.set(keyOf(name), { text, version });
  }

  /** Returns "changed" when the file is another one by now, and saves nothing then. */
  async function save(name: FileName, mayReplace = false): Promise<"saved" | "changed" | "failed"> {
    const key = keyOf(name);
    const mine = drafts.get(key);
    if (!mine) return "saved";
    const { text, version } = mine;
    let isChanged = false;
    const isDone = await change(async (project) => {
      const now = await read(project);
      if (!mayReplace && (now[name]?.version ?? null) !== version) return void (isChanged = true);
      if (now[name]) {
        const written = await filesOf(project).write(name, text, now[name].version);
        if (written.type === "changed") return void (isChanged = true);
      } else await make(project, name, text);
      // What the user wrote while it was saved stays a draft.
      const later = drafts.get(key);
      if (later === mine || later?.text === text) drafts.delete(key);
      else if (later) later.version = (await filesOf(project).read(name)).version;
      if (name === AGENTS && !now[CLAUDE]) await make(project, CLAUDE, INCLUDE);
    });
    return isChanged ? "changed" : isDone ? "saved" : "failed";
  }

  function makeTemplate(text = "", name = ""): Template {
    templates.value.push({ id: crypto.randomUUID(), name, text });
    return templates.value[templates.value.length - 1];
  }

  function removeTemplate(id: string): void {
    templates.value = templates.value.filter((template) => template.id !== id);
  }

  watch(
    openPath,
    () => {
      files.value = { [AGENTS]: null, [CLAUDE]: null };
      loadedFor.value = null;
      problem.value = "";
      replacing.value = null;
    },
    { flush: "sync" },
  );

  return {
    templates,
    files,
    loadedFor,
    problem,
    isBusy,
    isShared,
    replacing,
    load,
    use,
    share,
    draft,
    discard,
    write,
    save,
    makeTemplate,
    removeTemplate,
  };
});
