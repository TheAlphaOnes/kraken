import { onBeforeUnmount, shallowRef, type Ref } from "vue";

/**
 * Opens and closes what belongs to a button. `root` holds both. A press or a
 * Tab outside closes it. `leave` is for Escape, also outside, and a choice.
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
    document.addEventListener("keydown", leaveByKey);
  }

  function close() {
    isOpen.value = false;
    document.removeEventListener("pointerdown", closeFromOutside);
    document.removeEventListener("keydown", leaveByKey);
  }

  /** A press on plain text in it takes the focus away, and then the key does not go through `root`. */
  function leaveByKey(event: KeyboardEvent) {
    if (event.key !== "Escape" || event.defaultPrevented || isHeld()) return;
    event.preventDefault();
    leave();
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
