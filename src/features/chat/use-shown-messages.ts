import { computed, nextTick, shallowRef, watch, type Ref } from "vue";
import type { Chat } from "./chats-store";

/** Enough for a few screens. The rest is made when the user scrolls up to it. */
const PAGE = 20;
const NEAR_TOP = 600;

/** Where the user was reading in the chats that are not open. */
const places = new Map<string, { first: number; top: number }>();

/** Only the last messages of a long chat are in the page, and of a side chat only its own. */
export function useShownMessages(chat: () => Chat, scroller: Readonly<Ref<HTMLElement | null>>) {
  const place = places.get(chat().id);
  const least = () => chat().side?.from ?? 0;
  const lastPage = () => Math.max(least(), chat().messages.length - PAGE);
  const first = shallowRef(place?.first ?? lastPage());
  watch(
    () => chat().isLoaded,
    async () => {
      first.value = place?.first ?? lastPage();
      if (!place) return;
      await nextTick();
      if (scroller.value) scroller.value.scrollTop = place.top;
    },
  );
  const start = computed(() => Math.max(least(), Math.min(first.value, lastPage())));
  const shown = computed(() => chat().messages.slice(start.value));

  let isAdding = false;
  /** What the user reads stays where it is, because the new messages come above it. */
  async function showFrom(wanted: number): Promise<void> {
    const index = Math.max(least(), wanted);
    const element = scroller.value;
    if (!element || isAdding || index >= start.value) return;
    isAdding = true;
    const fromEnd = element.scrollHeight - element.scrollTop;
    first.value = index;
    await nextTick();
    element.scrollTop = element.scrollHeight - fromEnd;
    isAdding = false;
  }

  function showEarlier(): void {
    if (scroller.value && scroller.value.scrollTop < NEAR_TOP) void showFrom(start.value - PAGE);
  }

  /** For the next time that this chat is opened. */
  function keepPlace(isFollowing: boolean): void {
    const { id, isLoaded } = chat();
    // Left before it was read, so the place from before stays.
    if (!isLoaded) return;
    if (isFollowing || !scroller.value) places.delete(id);
    else places.set(id, { first: start.value, top: scroller.value.scrollTop });
  }

  return { shown, start, startTop: place?.top, showEarlier, showFrom, showAll: () => showFrom(0), keepPlace };
}
