import type { JSONContent } from "@tiptap/core";
import { defineStore } from "pinia";
import { shallowRef, type ShallowRef } from "vue";
import { releasePreview } from "../attachments";
import type { Attachment, Reply, UserMessage } from "../conversation";
import { toDocument } from "./content";

interface UnsentMessage {
  document: ShallowRef<JSONContent | null>;
  attachments: ShallowRef<Attachment[]>;
  replyTo: ShallowRef<Reply | undefined>;
}

/** The unsent message of each chat. It survives a visit to another chat or view. */
export const useDraftStore = defineStore("draft", () => {
  const drafts = new Map<string, UnsentMessage>();

  function draftOf(chatId: string): UnsentMessage {
    const known = drafts.get(chatId);
    if (known) return known;
    const draft = { document: shallowRef(null), attachments: shallowRef([]), replyTo: shallowRef() };
    drafts.set(chatId, draft);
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
  }

  return { draftOf, restore, append, remove };
});
