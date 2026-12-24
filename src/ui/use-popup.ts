import { onBeforeUnmount, shallowRef, type Ref } from "vue";

/**
 * Opens and closes what belongs to a button. `root` holds both. A press or a
 * Tab outside closes it. `leave` is for Escape and a choice.
 */
export function usePopup(
  root: Readonly<Ref<HTMLElement | null>>,
  onLeave: () => void,
  isHeld: () => boolean = () => false,
) {
  const isOpen = shallowRef(false);

  function open() {
    isOpen.value = true;
    document.addEventListener("pointerdown", closeFromOutside);
  }

  function close() {
    isOpen.value = false;
    document.removeEventListener("pointerdown", closeFromOutside);
  }

  function closeFromOutside(event: Event) {
    if (isHeld()) return;
    if (!root.value?.contains(event.target as Node)) close();
  }

  function handleFocusOut({ relatedTarget }: FocusEvent) {
    if (isHeld()) return;
    if (relatedTarget && !root.value?.contains(relatedTarget as Node)) close();
  }

  function leave() {
    close();
    onLeave();
  }

  onBeforeUnmount(close);
  return { isOpen, open, leave, handleFocusOut };
}
