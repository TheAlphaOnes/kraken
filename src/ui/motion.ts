import { animate, type MotionValue } from "motion-v";

/** Perceived length of each kind of movement, in seconds. */
export const GLIDE = { fast: 0.16, quick: 0.22, standard: 0.28, slow: 0.36 } as const;

const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)");

/** True when the system or the settings ask for no movement. */
export function isMotionOff(): boolean {
  return reducedMotion.matches || document.documentElement.dataset.motion === "off";
}

/**
 * Moves a value with a spring that never overshoots. If it is already moving,
 * it keeps its speed and bends toward the new target.
 */
export function glide(value: MotionValue<number>, target: number, seconds: number): void {
  if (isMotionOff()) {
    value.jump(target);
    return;
  }
  animate(value, target, { type: "spring", bounce: 0, visualDuration: seconds });
}
