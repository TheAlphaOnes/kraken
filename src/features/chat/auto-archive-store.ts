import { defineStore } from "pinia";
import { computed, shallowRef } from "vue";
import { useSettingsStore } from "../../lib/settings";
import { githubOf } from "../git/github-api";
import { gitOf } from "../project/git-api";
import { chatSpaceOf } from "../project/kraken-api";
import { useChatsStore, type Chat } from "./chats-store";
import { useDraftStore } from "./composer/draft-store";

/** Puts chats that nobody uses into the archive. When in doubt, a chat stays. */

const DAY = 86_400_000;
/** When this computer first had the feature. */
const SINCE_KEY = "kraken.auto-archive-since";
/** The same for merges. An earlier one says nothing about a chat that the user still has in the list. */
const MERGES_SINCE_KEY = "kraken.merge-archive-since";
/** After the start, which has enough to do. */
const FIRST_CHECK = 30_000;
const CHECK_EVERY = 3_600_000;
/** Each look asks GitHub once for each worktree. */
const LOOK_FOR_MERGES_EVERY = 600_000;

export const useAutoArchiveStore = defineStore("auto-archive", () => {
  const chats = useChatsStore();
  const drafts = useDraftStore();
  const settings = useSettingsStore();

  const archived = shallowRef<string[]>([]);
  /** Those that went by themselves, until the user takes note of them or brings them back. */
  const news = computed(() => archived.value.filter((id) => chats.chatOf(id)?.archivedByItself));

  const merged = new Set<string>();
  /** Empty when there is nothing worth telling. One that only got old can go without a word. */
  const newsText = computed(() => {
    const count = news.value.length;
    const isMerged = count > 0 && news.value.every((id) => merged.has(id));
    if (isMerged) return count === 1 ? "1 merged chat archived" : `${count} merged chats archived`;
    return count > 1 ? `${count} chats archived by themselves` : "";
  });

  /** Null when it cannot be kept, and then nothing is archived. */
  function since(key: string): number | null {
    try {
      const saved = Number(localStorage.getItem(key));
      if (saved > 0) return saved;
      localStorage.setItem(key, String(Date.now()));
      return Date.now();
    } catch (reason) {
      console.error("Could not remember since when chats are archived by themselves.", reason);
      return null;
    }
  }

  /** Nobody uses it for so long. */
  function isOld(chat: Chat): boolean {
    if (settings.archivesChatsAfter === "never") return false;
    const activeAt = Math.max(chat.updatedAt, chat.restoredAt ?? 0);
    return activeAt < Date.now() - Number(settings.archivesChatsAfter) * DAY;
  }

  /** Nothing keeps it, as far as memory tells. */
  function canGo(chat: Chat): boolean {
    return (
      !chat.isArchived &&
      !chat.keptFromArchive &&
      !chat.unseen &&
      // A damaged one has no time.
      chat.updatedAt > 0 &&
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

  /** When the user last wrote to it. The agent can merge the pull request itself and then still write. */
  async function lastWordAt(chat: Chat): Promise<number> {
    return chats.hold(chat.id, async () => {
      await chats.loadMessages(chat);
      const last = chat.messages.filter((message) => message.role === "user").pop();
      return last?.sentAt ?? chat.updatedAt;
    });
  }

  /** The pull request of its branch has all of its commits, and was merged after all that the user did here. */
  async function isMerged(chat: Chat): Promise<boolean> {
    const { project, worktree, restoredAt = 0 } = chat;
    const start = since(MERGES_SINCE_KEY);
    if (!worktree || start === null || (await gitOf(project).goneWorktree(worktree))) return false;
    const hub = await githubOf(worktree).look();
    const found = hub.type === "ready" ? hub.pullRequest : null;
    if (found?.state !== "merged" || !found.mergedAt) return false;
    const mergedAt = Date.parse(found.mergedAt);
    if (!(mergedAt > Math.max(start, restoredAt, chat.createdAt))) return false;
    // A commit from after the merge is nowhere else.
    const head = await gitOf(worktree).head();
    if (!head?.commit || !found.commit.startsWith(head.commit)) return false;
    return mergedAt > (await lastWordAt(chat));
  }

  let isChecking = false;
  /** Archives those that `isDue` names, one after the other. */
  async function archive(isDue: (chat: Chat) => boolean | Promise<boolean>, isForMerge = false): Promise<void> {
    if (isChecking) return;
    isChecking = true;
    try {
      for (const chat of chats.allChats()) {
        if (!canGo(chat)) continue;
        try {
          if (!(await isDue(chat)) || (await holdsWork(chat))) continue;
        } catch (reason) {
          console.error(`Could not tell whether “${chat.title}” can be archived, so it stays.`, reason);
          continue;
        }
        // Asked again, because the user can have opened it meanwhile.
        if (!canGo(chat) || (!isForMerge && !isOld(chat))) continue;
        await chats.setArchived(chat.id, true, true);
        if (isForMerge) merged.add(chat.id);
        archived.value = [...archived.value, chat.id];
      }
    } finally {
      isChecking = false;
    }
  }

  async function check(): Promise<void> {
    const start = since(SINCE_KEY);
    // A day to look around, also after an update.
    if (start !== null && Date.now() - start >= DAY) await archive(isOld);
  }

  async function lookForMerges(): Promise<void> {
    if (settings.archivesMergedChats) await archive(isMerged, true);
  }

  function checkNowAndThen(): void {
    since(SINCE_KEY);
    since(MERGES_SINCE_KEY);
    window.setTimeout(() => void check().then(lookForMerges), FIRST_CHECK);
    window.setInterval(() => void check(), CHECK_EVERY);
    window.setInterval(() => void lookForMerges(), LOOK_FOR_MERGES_EVERY);
  }

  function undo(): void {
    for (const id of news.value) void chats.setArchived(id, false);
    dismiss();
  }

  function dismiss(): void {
    archived.value = [];
  }

  return { newsText, undo, dismiss, checkNowAndThen };
});
