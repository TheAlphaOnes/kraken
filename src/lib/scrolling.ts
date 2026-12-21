const SHOWN_AFTER_SCROLL = 700;

/** Marks what scrolls with `data-scrolling`, so its scrollbar shows only then. */
export function markScrolling(): void {
  const timers = new WeakMap<Element, number>();
  document.addEventListener(
    "scroll",
    ({ target }) => {
      const element = target instanceof Element ? target : document.documentElement;
      window.clearTimeout(timers.get(element));
      element.toggleAttribute("data-scrolling", true);
      timers.set(
        element,
        window.setTimeout(() => element.removeAttribute("data-scrolling"), SHOWN_AFTER_SCROLL),
      );
    },
    { capture: true, passive: true },
  );
}
