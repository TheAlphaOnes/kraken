/** Marks a view that stands in the right sidebar, beside another one in the center. */
const BESIDE = "[data-beside]";

export const isBeside = (element: Element | null) => Boolean(element?.closest(BESIDE));

/** Two views can be open, and each has keys for the whole window. They belong to the one with the focus. */
export function hasKeys(view: Element | null, { target }: KeyboardEvent): boolean {
  const focused = target instanceof Element ? target.closest(BESIDE) : null;
  return focused === (view?.closest(BESIDE) ?? null);
}
