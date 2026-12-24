import { defineStore } from "pinia";
import { computed, shallowRef, watch } from "vue";
import { useChatsStore, type Chat } from "../chat/chats-store";
import { githubOf, type Waiting } from "../git/github-api";
import { useProjectStore } from "../project/project-store";

const MINUTE = 60_000;
const SEEN_KEY = "kraken.inbox-seen";

/** Something on GitHub, and the project that it belongs to. */
export interface Task extends Waiting {
  project: string;
}

/** All that waits for the user: chats, and what GitHub has for each project. */
export const useInboxStore = defineStore("inbox", () => {
  const projects = useProjectStore();
  const chats = useChatsStore();

  const found = shallowRef<Record<string, Task[]>>({});
  /** One text can be true for several projects, such as a login that is missing. */
  const problems = shallowRef<string[]>([]);
  const isLooking = shallowRef(false);
  let lookedAt = 0;

  const tasks = computed(() => {
    const known = new Set<string>();
    // Two folders can be of the same repository.
    return Object.values(found.value)
      .flat()
      .filter(
        ({ url, project }) =>
          projects.projects.some(({ path }) => path === project) && !known.has(url) && known.add(url),
      )
      .sort((a, b) => b.updatedAt.localeCompare(a.updatedAt));
  });

  const waitingChats = computed<Chat[]>(() => chats.allChats().filter((chat) => chats.isWaiting(chat) || chat.unseen));

  async function look(): Promise<void> {
    if (isLooking.value) return;
    isLooking.value = true;
    lookedAt = Date.now();
    const failed = new Set<string>();
    const next: Record<string, Task[]> = {};
    // One after the other, because GitHub limits how much one asks at once.
    for (const { path, isMissing } of projects.projects) {
      if (isMissing) continue;
      try {
        next[path] = (await githubOf(path).waiting()).map((task) => ({ ...task, project: path }));
      } catch (reason) {
        next[path] = found.value[path] ?? [];
        failed.add(String(reason));
      }
      found.value = { ...found.value, [path]: next[path] };
    }
    problems.value = [...failed];
    isLooking.value = false;
  }

  /** What the user saw on the page. The same thing with another problem is new again. */
  const keyOf = ({ url, why }: Task) => `${why} ${url}`;
  const seen = shallowRef(new Set<string>(readSeen()));
  const hasNews = computed(
    () => waitingChats.value.length > 0 || tasks.value.some((task) => !seen.value.has(keyOf(task))),
  );
  function markSeen(): void {
    seen.value = new Set(tasks.value.map(keyOf));
    localStorage.setItem(SEEN_KEY, JSON.stringify([...seen.value]));
  }

  const isDue = () => document.hasFocus() && Date.now() - lookedAt > 10 * MINUTE;
  window.setInterval(() => isDue() && void look(), MINUTE);
  watch(
    () => projects.isReady,
    (isReady) => isReady && void look(),
    { immediate: true },
  );

  return { tasks, waitingChats, problems, isLooking, hasNews, look, markSeen };
});

function readSeen(): string[] {
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(SEEN_KEY) ?? "[]");
    return Array.isArray(saved) ? saved.map(String) : [];
  } catch {
    return []; // Then all of it is new once more.
  }
}
