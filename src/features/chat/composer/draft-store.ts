import type { JSONContent } from "@tiptap/core";
import { defineStore } from "pinia";
import { effectScope, shallowRef, watch, type ShallowRef } from "vue";
import { beforeLeaving } from "../../../lib/leaving";
import { readValue, writeValue } from "../../../lib/local-store";
import { attachmentFromFile, releasePreview, withPreview } from "../attachments";
import type { Attachment, Reply, UserMessage } from "../conversation";
import { toDocument } from "./content";

interface UnsentMessage {
  document: ShallowRef<JSONContent | null>;
  attachments: ShallowRef<Attachment[]>;
  replyTo: ShallowRef<Reply | undefined>;
}

interface SavedDraft {
  /** The project of a chat without a message, which has no file yet. */
  project?: string;
  document: JSONContent | null;
  attachments: Attachment[];
  replyTo?: Reply;
}

const KEY = "chat-drafts";
const SAVE_DELAY = 1000;
/** The app does not show before, so it must not wait for a database that hangs. */
const LOAD_TIME = 2000;

function hasText(node: JSONContent | null): boolean {
  if (!node) return false;
  return Boolean(node.text) || node.type === "mention" || (node.content ?? []).some(hasText);
}

/** The unsent message of each chat. It survives a visit to another chat or view, and a restart. */
export const useDraftStore = defineStore("draft", () => {
  const drafts = new Map<string, UnsentMessage>();
  /** The project of each chat that was still empty, by the id of the chat. */
  const projects = new Map<string, string>();
  const error = shallowRef<string | null>(null);
  /** The saved ones could not be read, so it is not known which chats have one. */
  let isUnread = false;
  let projectOfEmpty: (chatId: string) => string | undefined = () => undefined;
  let timer: number | undefined;
  const scope = effectScope(true);

  /** Before the first chat shows. */
  async function load(): Promise<void> {
    try {
      const late = new Promise<never>((_, reject) => window.setTimeout(reject, LOAD_TIME, "It took too long."));
      const saved = (await Promise.race([readValue<Record<string, SavedDraft>>(KEY), late])) ?? {};
      for (const [chatId, { project, document, attachments, replyTo }] of Object.entries(saved)) {
        const draft = draftOf(chatId);
        draft.document.value = document;
        draft.attachments.value = attachments.map((kept) =>
          kept.file
            ? { ...attachmentFromFile(kept.file), id: kept.id, name: kept.name, path: kept.path }
            : withPreview(kept),
        );
        draft.replyTo.value = replyTo;
        if (project) projects.set(chatId, project);
      }
    } catch (reason) {
      isUnread = true;
      error.value = `Could not read your unsent messages: ${String(reason)}`;
    }
  }

  async function save(): Promise<void> {
    window.clearTimeout(timer);
    timer = undefined;
    const saved: Record<string, SavedDraft> = {};
    for (const [chatId, { document, attachments, replyTo }] of drafts) {
      if (!hasText(document.value) && attachments.value.length === 0) continue;
      saved[chatId] = {
        project: projectOfEmpty(chatId) ?? projects.get(chatId),
        // The database takes no reactive copies.
        document: JSON.parse(JSON.stringify(document.value)) as JSONContent | null,
        // The address of a thumbnail ends with the page.
        attachments: attachments.value.map(({ previewUrl: _, ...kept }) => kept),
        replyTo: replyTo.value && { ...replyTo.value },
      };
    }
    try {
      await writeValue(KEY, saved);
      error.value = null;
    } catch (reason) {
      error.value = `Could not keep your unsent messages: ${String(reason)}`;
    }
  }
  beforeLeaving(save);

  function saveSoon(): void {
    timer ??= window.setTimeout(() => void save(), SAVE_DELAY);
  }

  /** Whether something of the user may stand in the message box of a chat. */
  function hasUnsent(chatId: string): boolean {
    const draft = drafts.get(chatId);
    if (isUnread || !draft) return isUnread;
    return hasText(draft.document.value) || draft.attachments.value.length > 0 || Boolean(draft.replyTo.value);
  }

  /** An empty chat of a project whose message was not sent before the app closed. */
  function takeUnsent(project: string): string | undefined {
    const id = [...projects].find(([, of]) => of === project)?.[0];
    if (id) projects.delete(id);
    return id;
  }

  /** `find` tells the project of a chat that has no message yet. */
  function followEmpty(find: typeof projectOfEmpty): void {
    projectOfEmpty = find;
  }

  function draftOf(chatId: string): UnsentMessage {
    const known = drafts.get(chatId);
    if (known) return known;
    const draft: UnsentMessage = { document: shallowRef(null), attachments: shallowRef([]), replyTo: shallowRef() };
    drafts.set(chatId, draft);
    // Not in the scope of the message box that asks for it first.
    scope.run(() => watch([draft.document, draft.attachments, draft.replyTo], saveSoon));
    return draft;
  }

  /** Puts a message back, to write it in another way. */
  function restore(chatId: string, message: UserMessage): void {
    const draft = draftOf(chatId);
    draft.document.value = toDocument(message);
    draft.attachments.value = message.attachments;
    draft.replyTo.value = message.replyTo;
  }

  /** Adds to what is already written. */
  function append(chatId: string, content: UserMessage["content"]): void {
    const { document } = draftOf(chatId);
    const written = document.value?.content?.filter((line) => line.content?.length) ?? [];
    document.value = { type: "doc", content: [...written, ...(toDocument({ content }).content ?? [])] };
  }

  function remove(chatId: string): void {
    drafts.get(chatId)?.attachments.value.forEach(releasePreview);
    drafts.delete(chatId);
    projects.delete(chatId);
    saveSoon();
  }

  return { error, load, hasUnsent, takeUnsent, followEmpty, draftOf, restore, append, remove };
});
