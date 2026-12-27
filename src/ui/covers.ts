import { onBeforeUnmount, onMounted, type Ref } from "vue";

/** What lies above the views now, such as a menu. A page of the web is drawn above the whole app, so it gives way. */
const covers = new Set<HTMLElement>();

export function useCover(element: Readonly<Ref<HTMLElement | null>>) {
  let own: HTMLElement | null = null;
  onMounted(() => {
    own = element.value;
    if (own) covers.add(own);
  });
  onBeforeUnmount(() => own && covers.delete(own));
}

/** `element` is what asks. What it is in does not cover it. */
export function isCovered(place: DOMRect, element: HTMLElement): boolean {
  return [...covers].some((cover) => {
    if (cover.contains(element)) return false;
    // A modal also dims what is beside it.
    if (cover instanceof HTMLDialogElement) return cover.open;
    const { left, right, top, bottom } = cover.getBoundingClientRect();
    return left < place.right && right > place.left && top < place.bottom && bottom > place.top;
  });
}
