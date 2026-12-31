import type { Editor } from "@tiptap/core";
import { computed, onBeforeUnmount, watch, type ShallowRef } from "vue";
import type { createLiveWords } from "./live-words";
import { useVoiceStore } from "./voice-store";

/**
 * Ties a text field to what is said for it under `id`: the words show in it while the user speaks, and the
 * recording stops when nobody sees the field. What was said is still written.
 */
export function useDictation(
  id: string,
  liveWords: ReturnType<typeof createLiveWords>,
  editor: Readonly<ShallowRef<Editor | undefined>>,
  isShown: () => boolean = () => true,
) {
  const voice = useVoiceStore();
  const dictation = computed(() => voice.dictationOf(id));
  voice.writesTo(id, liveWords.writer);
  // Out of sight, the live words would scroll to where they are.
  watch([() => dictation.value?.turns, editor, isShown], ([turns, , shown]) =>
    liveWords.show(shown ? (turns ?? []) : []),
  );
  watch(
    () => !dictation.value,
    (isOver) => isOver && liveWords.end(),
  );
  const stopUnseen = () => voice.recording === id && voice.stop();
  watch(isShown, (shown) => !shown && stopUnseen());
  onBeforeUnmount(stopUnseen);
  return dictation;
}
