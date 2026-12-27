const FIELD = "input, textarea, [contenteditable]:not([contenteditable=false])";

function isOnSelection({ clientX, clientY }: MouseEvent): boolean {
  const selection = window.getSelection();
  if (!selection || selection.isCollapsed) return false;
  return [...selection.getRangeAt(0).getClientRects()].some(
    ({ left, right, top, bottom }) => clientX >= left && clientX <= right && clientY >= top && clientY <= bottom,
  );
}

/** The menu of the engine offers to reload the page, which is no action of an app. Text keeps it, for copy and paste. */
export function hideSystemMenu(): void {
  window.addEventListener("contextmenu", (event) => {
    const isField = event.target instanceof Element && event.target.closest(FIELD);
    if (!isField && !isOnSelection(event)) event.preventDefault();
  });
}
