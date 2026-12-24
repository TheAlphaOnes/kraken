import { onScopeDispose, watch, type Ref } from "vue";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { GLIDE } from "../../ui/motion";

/** Shows the macOS window buttons only while the space they sit in is open. */
export function useWindowControls(spaceOpen: Readonly<Ref<boolean>>): void {
  if (!isTauri()) return;

  let pending: number | undefined;
  const setVisible = (visible: boolean) =>
    invoke("set_window_controls_visible", { visible }).catch((error: unknown) =>
      console.error("Could not update the window buttons.", error),
    );

  watch(
    spaceOpen,
    (isOpen, wasOpen) => {
      window.clearTimeout(pending);
      // On opening, the buttons wait until the sidebar is under them.
      const opening = isOpen && wasOpen === false;
      if (opening) pending = window.setTimeout(setVisible, GLIDE.standard * 1000, true);
      else void setVisible(isOpen);
    },
    { immediate: true },
  );
  onScopeDispose(() => window.clearTimeout(pending));
}

/** The window stays hidden until the page has its theme. In the color of the theme, for the moment before the first paint. */
export function showWindow(): void {
  const background = getComputedStyle(document.documentElement).getPropertyValue("--bg-root").trim();
  invoke("show_window", { background }).catch((error: unknown) => console.error("Could not show the window.", error));
}
