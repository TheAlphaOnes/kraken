import { defineStore, storeToRefs } from "pinia";
import { shallowRef } from "vue";
import { fileSize } from "../../lib/file-size";
import { useSettingsStore } from "../../lib/settings";
import { chatSpaceOf } from "../project/kraken-api";
import { useProjectStore } from "../project/project-store";
import { useChatsStore, type Chat } from "./chats-store";

/**
 * How much room the chats take. Rust rewrites their files (`chat_space.rs`): files inside an old chat move beside
 * it at any time, and what steps printed goes only when the user chose that.
 */

/** When the user frees up space by hand and chose no time. */
export const MANUAL_DAYS = 7;
const DAY = 86_400_000;
/** After the start, which has enough to do. */
const FIRST_SWEEP = 30_000;
const SWEEP_EVERY = 3_600_000;

export const useChatSpaceStore = defineStore("chat-space", () => {
  const chats = useChatsStore();
  const settings = useSettingsStore();
  const projects = useProjectStore();
  const { openPath } = storeToRefs(projects);

  /** Of the chats of the open project, in bytes. Null until it is measured. */
  const size = shallowRef<number | null>(null);
  const freeable = shallowRef(0);
  const isMeasuring = shallowRef(false);
  /** While the user frees up space. */
  const progress = shallowRef<{ done: number; of: number } | null>(null);
  /** What came of that. */
  const outcome = shallowRef("");
  const problem = shallowRef("");

  const chosenDays = () => (settings.freesChatsAfter === "never" ? null : Number(settings.freesChatsAfter));
  const daysAgo = (days: number) => Date.now() - days * DAY;

  const everyChat = (): Chat[] => [...chats.allChats(), ...chats.archivedChats()];
  const candidates = (project: string) =>
    everyChat().filter((chat) => chat.project === project && chats.canRewrite(chat.id));

  /** Says how many of them failed, and why the first did. */
  const sumUp = (failures: string[]) =>
    failures.length === 0
      ? ""
      : `${failures.length === 1 ? "1 chat" : `${failures.length} chats`} stayed as before. ${failures[0]}`;

  let lastMeasure = 0;
  /** Looks without changing anything. */
  async function measure(): Promise<void> {
    const mine = ++lastMeasure;
    const project = openPath.value;
    size.value = null;
    freeable.value = 0;
    problem.value = "";
    isMeasuring.value = Boolean(project);
    if (!project) return;
    try {
      await chats.load(project);
      const space = chatSpaceOf(project);
      const total = await space.size();
      const before = daysAgo(chosenDays() ?? MANUAL_DAYS);
      const failures: string[] = [];
      let sum = 0;
      for (const { id } of candidates(project)) {
        if (mine !== lastMeasure) return;
        sum += await space.tidy(id, before, true).catch((reason) => (failures.push(String(reason)), 0));
      }
      if (mine !== lastMeasure) return;
      size.value = total;
      freeable.value = sum;
      problem.value = sumUp(failures);
    } catch (reason) {
      if (mine === lastMeasure) problem.value = `Could not measure the chats. ${String(reason)}`;
    } finally {
      if (mine === lastMeasure) isMeasuring.value = false;
    }
  }

  /** How many bytes it freed. Null when the chat has to stay as it is now. */
  async function tidy({ id, project }: Chat, before: number | null): Promise<number | null> {
    let freed = 0;
    const isDone = await chats.rewrite(id, async () => {
      freed = await chatSpaceOf(project).tidy(id, before);
    });
    return isDone ? freed : null;
  }

  let isStopped = false;
  function stop(): void {
    isStopped = true;
  }

  /** Cleans the chats of the open project at once. It can be stopped between two chats. */
  async function freeUp(): Promise<void> {
    const project = openPath.value;
    if (!project || progress.value) return;
    const before = daysAgo(chosenDays() ?? MANUAL_DAYS);
    const list = candidates(project);
    const failures: string[] = [];
    let freed = 0;
    isStopped = false;
    outcome.value = "";
    for (const [done, chat] of list.entries()) {
      if (isStopped) break;
      progress.value = { done, of: list.length };
      freed += (await tidy(chat, before).catch((reason) => (failures.push(String(reason)), 0))) ?? 0;
    }
    progress.value = null;
    await measure();
    // The user can look at another project by now.
    if (project !== openPath.value) return;
    outcome.value = `${isStopped ? "Stopped. " : ""}Freed ${fileSize(freed)}.`;
    problem.value ||= sumUp(failures);
  }

  /** Chats that were looked at, so that their files are not read again and again. */
  const swept = new Set<string>();
  let isSweeping = false;

  /** What needs no click: files move out of old chats, and the chosen clean-up runs. */
  async function sweep(): Promise<void> {
    if (isSweeping) return;
    isSweeping = true;
    try {
      for (const chat of everyChat()) {
        // Asked each time, because the user can turn it off meanwhile.
        const days = chosenDays();
        const before = days === null ? null : daysAgo(days);
        const activeAt = Math.max(chat.updatedAt, chat.restoredAt ?? 0);
        const key = `${chat.id}:${activeAt}:${before !== null && activeAt < before}`;
        const isThere = projects.places.some(({ path, isMissing }) => path === chat.project && !isMissing);
        if (swept.has(key) || !isThere || !chats.canRewrite(chat.id)) continue;
        try {
          if ((await tidy(chat, before)) !== null) swept.add(key);
        } catch (reason) {
          // Once, and not every hour.
          swept.add(key);
          chats.error = `Could not free up space in “${chat.title}”. ${String(reason)}`;
        }
      }
    } finally {
      isSweeping = false;
    }
  }

  function sweepNowAndThen(): void {
    window.setTimeout(() => void sweep(), FIRST_SWEEP);
    window.setInterval(() => void sweep(), SWEEP_EVERY);
  }

  return { size, freeable, isMeasuring, progress, outcome, problem, measure, freeUp, stop, sweepNowAndThen };
});
