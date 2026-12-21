import type { JSONContent } from "@tiptap/core";
import { defineStore } from "pinia";
import { shallowRef, type ShallowRef } from "vue";
import { releasePreview } from "../attachments";
import type { Attachment } from "../conversation";

interface UnsentMessage {
  document: ShallowRef<JSONContent | null>;
  attachments: ShallowRef<Attachment[]>;
}

/** The unsent message of each chat. It survives a visit to another chat or view. */
export const useDraftStore = defineStore("draft", () => {
  const drafts = new Map<string, UnsentMessage>();

  function draftOf(chatId: string): UnsentMessage {
    const known = drafts.get(chatId);
    if (known) return known;
    const draft = { document: shallowRef(null), attachments: shallowRef([]) };
    drafts.set(chatId, draft);
    return draft;
  }

  function remove(chatId: string): void {
    drafts.get(chatId)?.attachments.value.forEach(releasePreview);
    drafts.delete(chatId);
  }

  return { draftOf, remove };
});
