import { onBeforeUnmount, onMounted, type Ref } from "vue";
import { motionValue, type MotionValue } from "motion-v";

/** A motion value written to a CSS variable on the element, without re-rendering Vue. */
export function useCssMotionValue(
  element: Readonly<Ref<HTMLElement | null>>,
  variable: `--${string}`,
  initial: number,
): MotionValue<number> {
  const value = motionValue(initial);
  const write = (next: number) => element.value?.style.setProperty(variable, String(next));

  onMounted(() => write(value.get()));
  const stopListening = value.on("change", write);
  onBeforeUnmount(() => {
    stopListening();
    value.stop();
  });

  return value;
}
