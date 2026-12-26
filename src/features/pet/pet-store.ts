import { defineStore } from "pinia";
import { shallowReactive, shallowRef } from "vue";
import type { CatPlace } from "../../lib/settings";

/** A place where the cat can stand. */
export interface Perch {
  element: HTMLElement;
  /** How wide it is, in CSS pixels. */
  room: number;
  /** How far the floor is below the element. */
  drop: number;
}

/** The places that are there now, and whether the user carries the cat. */
export const usePetStore = defineStore("pet", () => {
  const perches = shallowReactive(new Map<CatPlace, Perch>());
  /** Where each one was, for a cat that stood there when it went away. */
  const last = new Map<CatPlace, DOMRect>();
  const isCarried = shallowRef(false);
  /** Where it would land now. */
  const target = shallowRef<CatPlace | null>(null);

  return { perches, last, isCarried, target };
});
