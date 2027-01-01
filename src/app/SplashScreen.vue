<script setup lang="ts">
import { storeToRefs } from "pinia";
import { onBeforeUnmount, onMounted, shallowRef, useTemplateRef, watch, watchEffect } from "vue";
import { useProjectStore } from "../features/project/project-store";
import { useSettingsStore } from "../lib/settings";
import { isMotionOff } from "../ui/motion";
import {
  LiquidMetalShapes,
  ShaderFitOptions,
  ShaderMount,
  getShaderColorFromString,
  liquidMetalFragmentShader,
  toProcessedLiquidMetal,
} from "@paper-design/shaders";
import gem from "../assets/brand/gem.svg";

const { isReady } = storeToRefs(useProjectStore());
const settings = useSettingsStore();

const host = useTemplateRef<HTMLElement>("host");
let mount: ShaderMount | undefined;
let imageUrl: string | undefined;

/** Shown once per launch, not again on every hot reload. */
const KEY = "kraken-splash-at";
const isReload = Date.now() - Number(sessionStorage.getItem(KEY) ?? 0) < 10_000;
if (!isReload) sessionStorage.setItem(KEY, String(Date.now()));

/** The time that the user wants to watch it. A key or a click ends it. Without movement there is nothing to wait for. */
const LEAST_TIME = 5000;
/** For a start that hangs. The app behind it says what is wrong. */
const MOST_TIME = 8000;

const isShown = shallowRef(!isReload && settings.splash);
const wasSeen = shallowRef(isMotionOff());

const emit = defineEmits<{ gone: [] }>();
watch(isShown, (isShown) => isShown || emit("gone"), { immediate: true });

function skip() {
  isShown.value = false;
}

watchEffect(() => {
  if (isReady.value && wasSeen.value) skip();
});

function token(name: string, fallback: string): string {
  const value = getComputedStyle(document.documentElement).getPropertyValue(name).trim();
  return value || fallback;
}

async function showMetal() {
  if (!host.value || isMotionOff()) return;

  const accent = token("--accent", "#fab283");
  const tint = token("--text-primary", "#eeeeee");
  const back = token("--bg-root", "#0a0a0a");

  const element = host.value;
  const processed = await toProcessedLiquidMetal(gem);
  imageUrl = URL.createObjectURL(processed.pngBlob);
  const image = new Image();
  image.src = imageUrl;
  await image.decode();
  if (!isShown.value) return clear();

  mount = new ShaderMount(
    element,
    liquidMetalFragmentShader,
    {
      u_colorBack: getShaderColorFromString(back),
      u_colorTint: getShaderColorFromString(tint),
      u_image: image,
      u_repetition: 2,
      u_shiftRed: 0.3,
      u_shiftBlue: 0.3,
      u_contour: 0.4,
      u_softness: 0.1,
      u_distortion: 0.07,
      u_angle: 70,
      u_shape: LiquidMetalShapes.none,
      u_isImage: true,
      u_fit: ShaderFitOptions.contain,
      u_scale: 0.6,
      u_rotation: 0,
      u_offsetX: 0,
      u_offsetY: 0,
      u_originX: 0.5,
      u_originY: 0.5,
      u_worldWidth: 0,
      u_worldHeight: 0,
    },
    { alpha: true, premultipliedAlpha: false },
    1,
    0,
    undefined,
    undefined,
    ["u_image"],
  );

  // The accent is the light that moves over the metal.
  mount.setUniforms({ u_colorTint: getShaderColorFromString(accent) });
}

/** The shader holds the graphics card until it is told to let go. */
function clear() {
  mount?.dispose();
  mount = undefined;
  if (imageUrl) URL.revokeObjectURL(imageUrl);
  imageUrl = undefined;
}

const timers: number[] = [];
onMounted(async () => {
  if (!isShown.value) return;
  window.addEventListener("keydown", skip, { once: true, capture: true });
  timers.push(window.setTimeout(skip, MOST_TIME));
  try {
    await showMetal();
  } catch (reason) {
    console.error("Could not draw the splash screen.", reason);
  }
  timers.push(window.setTimeout(() => (wasSeen.value = true), LEAST_TIME));
});

watch(isShown, () => {
  timers.forEach(window.clearTimeout);
  window.removeEventListener("keydown", skip, { capture: true });
});
onBeforeUnmount(clear);
</script>

<template>
  <Transition name="splash" @after-leave="clear">
    <div v-if="isShown" class="splash" aria-hidden="true" @pointerdown="skip">
      <div ref="host" class="shader" />
    </div>
  </Transition>
</template>

<style scoped>
.splash {
  position: fixed;
  inset: 0;
  z-index: 100;
  display: grid;
  place-items: center;
  overflow: hidden;
  background: var(--bg-root);
}

.shader {
  width: min(420px, 62vw);
  aspect-ratio: 1;
}

.splash-leave-active {
  pointer-events: none;
  transition: opacity 300ms var(--ease-out);
}

.splash-leave-to {
  opacity: 0;
}
</style>
