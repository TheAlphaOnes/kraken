import { defineStore } from "pinia";
import { computed, shallowRef } from "vue";
import { useSettingsStore } from "../../lib/settings";
import { gitOf } from "../project/git-api";
import { chatSpaceOf } from "../project/kraken-api";
import { useChatsStore, type Chat } from "./chats-store";
import { useDraftStore } from "./composer/draft-store";

/** Puts chats that nobody uses into the archive. When in doubt, a chat stays. */

const DAY = 86_400_000;
/** When this computer first had the feature. */
const SINCE_KEY = "kraken.auto-archive-since";
/** After the start, which has enough to do. */
const FIRST_CHECK = 30_000;
const CHECK_EVERY = 3_600_000;

export const useAutoArchiveStore = defineStore("auto-archive", () => {
  const chats = useChatsStore();
  const drafts = useDraftStore();
  const settings = useSettingsStore();

  const archived = shallowRef<string[]>([]);
  /** Those that went by themselves, until the user takes note of them or brings them back. */
  const news = computed(() => archived.value.filter((id) => chats.chatOf(id)?.archivedByItself));

  /** Null when it cannot be kept, and then nothing is archived. */
  function since(): number | null {
    try {
      const saved = Number(localStorage.getItem(SINCE_KEY));
      if (saved > 0) return saved;
      localStorage.setItem(SINCE_KEY, String(Date.now()));
      return Date.now();
    } catch (reason) {
      console.error("Could not remember since when chats are archived by themselves.", reason);
      return null;
    }
  }

  /** As far as memory tells. */
  function isDue(chat: Chat): boolean {
    if (settings.archivesChatsAfter === "never") return false;
    const activeAt = Math.max(chat.updatedAt, chat.restoredAt ?? 0);
    return (
      !chat.isArchived &&
      !chat.keptFromArchive &&
      !chat.unseen &&
      // A damaged one has no time.
      activeAt > 0 &&
      activeAt < Date.now() - Number(settings.archivesChatsAfter) * DAY &&
      chats.isAtRest(chat.id) &&
      !drafts.hasUnsent(chat.id) &&
      // Words to a subagent are kept by the id of its first turn.
      !chats
        .subagentsOf(chat)
        .some(({ id }) => chats.threadOf(chat, id).some((turn) => chats.wordsToSubagents.get(turn.id)?.trim()))
    );
  }

  /** What only the disk tells: messages that wait in its file, and changes in its worktree. */
  async function holdsWork({ id, project, worktree }: Chat): Promise<boolean> {
    if (await chatSpaceOf(project).waits(id)) return true;
    if (!worktree || (await gitOf(project).goneWorktree(worktree))) return false;
    const changes = await gitOf(worktree).changes();
    return changes === null || changes.length > 0;
  }

  let isChecking = false;
  async function check(): Promise<void> {
    const start = since();
    // A day to look around, also after an update.
    if (isChecking || start === null || Date.now() - start < DAY) return;
    isChecking = true;
    try {
      for (const chat of chats.allChats()) {
        if (!isDue(chat)) continue;
        const isBusy = await holdsWork(chat).catch((reason) => {
          console.error(`Could not tell whether “${chat.title}” can be archived, so it stays.`, reason);
          return true;
        });
        // Asked again, because the user can have opened it meanwhile.
        if (isBusy || !isDue(chat)) continue;
        await chats.setArchived(chat.id, true, true);
        archived.value = [...archived.value, chat.id];
      }
    } finally {
      isChecking = false;
    }
  }

  function checkNowAndThen(): void {
    since();
    window.setTimeout(() => void check(), FIRST_CHECK);
    window.setInterval(() => void check(), CHECK_EVERY);
  }

  function undo(): void {
    for (const id of news.value) void chats.setArchived(id, false);
    dismiss();
  }

  function dismiss(): void {
    archived.value = [];
  }

  return { news, undo, dismiss, checkNowAndThen };
});
