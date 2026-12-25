import { defineStore, storeToRefs } from "pinia";
import { computed, shallowReactive, shallowRef, watch } from "vue";
import { themeRevision } from "../../lib/theme";
import type { BackgroundTask } from "../chat/agents/agent";
import { useChatsStore, type Chat } from "../chat/chats-store";
import { terminalApi } from "./api";
import { UNSEEN, useTerminalsStore } from "./terminals-store";
import { readTerminalTheme } from "./theme";

interface OpenedTask {
  /** Its terminal, which stays after the task has ended. */
  id: number;
  chat: Chat;
  /** As it was last. The chat forgets a task soon after its end. */
  task: BackgroundTask;
  /** The id of the agent that started it. */
  agent: string;
}

export const keyOf = (task: BackgroundTask) => `${task.source}:${task.id}`;

const find = (chat: Chat, key: string) => chat.tasks.find((task) => keyOf(task) === key);

/** The background tasks of the open chat. Each gets a terminal of its own when the user opens it. */
export const useTaskTerminalsStore = defineStore("task-terminals", () => {
  const chats = useChatsStore();
  const terminals = useTerminalsStore();
  const { shownTask } = storeToRefs(terminals);
  const opened = shallowReactive(new Map<string, OpenedTask>());
  const error = shallowRef<string | null>(null);

  function agentOf(chat: Chat, task: BackgroundTask): string {
    return chats.subagentsOf(chat).find(({ id }) => id === task.subagent)?.provider ?? chat.setup.agent;
  }

  /** What runs, and what has ended but is still open. */
  const items = computed(() => {
    const chat = chats.active;
    if (!chat) return [];
    const kept = [...opened].filter(([key, item]) => item.chat.id === chat.id && !find(chat, key));
    return [
      ...kept.map(([key, { task, agent }]) => ({ key, task, agent })),
      ...chat.tasks.map((task) => ({ key: keyOf(task), task, agent: agentOf(chat, task) })),
    ];
  });

  /** The terminal in front, when it is that of a task. */
  const shownId = computed(() => {
    const item = opened.get(shownTask.value ?? "");
    return item && (item.chat.id === chats.active?.id || chats.aside.has(item.chat.id)) ? item.id : null;
  });

  async function show(key: string, chat = chats.active): Promise<void> {
    error.value = null;
    const task = chat && find(chat, key);
    if (!opened.has(key) && chat && task) {
      try {
        // Before that, the list of the shells would close it again.
        await terminals.load();
        const id = await task.follow(terminals.gridSize ?? UNSEEN, readTerminalTheme());
        // A second click was faster.
        if (opened.has(key)) await terminalApi.close(id);
        else opened.set(key, { id, chat, task: find(chat, key) ?? task, agent: agentOf(chat, task) });
      } catch (reason) {
        error.value = String(reason);
        return;
      }
    }
    if (opened.has(key)) terminals.showTask(key);
  }

  /** Closes its terminal. The task goes on. */
  function close(key: string): void {
    const item = opened.get(key);
    if (shownTask.value === key) terminals.hideTask();
    if (!item) return;
    opened.delete(key);
    terminalApi.close(item.id).catch((reason) => (error.value = String(reason)));
  }

  watch(
    () => [...opened].map(([key, { chat }]) => ({ key, chat, task: find(chat, key), isThere: chats.has(chat.id) })),
    (now) => {
      for (const { key, chat, task, isThere } of now) {
        const item = opened.get(key);
        if (!item) continue;
        if (!isThere) close(key);
        else if (task && task !== item.task) opened.set(key, { ...item, chat, task });
        // Its agent went away before it could tell.
        else if (!task && item.task.endedAt === undefined)
          opened.set(key, { ...item, task: { ...item.task, status: "ended", endedAt: Date.now() } });
      }
    },
  );

  watch(themeRevision, () => {
    for (const { id } of opened.values()) {
      terminalApi.setTheme(id, readTerminalTheme()).catch((reason) => (error.value = String(reason)));
    }
  });

  return { items, shownId, error, show, close };
});
