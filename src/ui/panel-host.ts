import type { InjectionKey, Ref } from "vue";

/** A panel that can close by itself. What opens from it and lies outside of it, such as a menu, belongs to it. */
export interface PanelHost {
  isOpen: Readonly<Ref<boolean>>;
  /** Keeps it open until the returned function is called. */
  hold: () => () => void;
}

export const PANEL_HOST: InjectionKey<PanelHost> = Symbol("panel host");
