<script setup lang="ts">
import { onBeforeUnmount, onMounted, shallowRef, useTemplateRef } from "vue";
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

const host = useTemplateRef<HTMLElement>("host");
let mount: ShaderMount | undefined;
let imageUrl: string | undefined;

/** Shown once per launch, not again on every hot reload. */
const KEY = "kraken-splash-at";
const last = Number(sessionStorage.getItem(KEY) ?? 0);
const skip = Date.now() - last < 10_000;
if (!skip) sessionStorage.setItem(KEY, String(Date.now()));

const done = shallowRef(skip || !useSettingsStore().splash);
const motionOff = isMotionOff();

function token(name: string, fallback: string): string {
  const value = getComputedStyle(document.documentElement).getPropertyValue(name).trim();
  return value || fallback;
}

onMounted(async () => {
  if (skip || done.value) return;
  window.setTimeout(() => (done.value = true), motionOff ? 800 : 4800);
  if (!host.value) return;

  const accent = token("--accent", "#fab283");
  const tint = token("--text-primary", "#eeeeee");
  const back = token("--bg-root", "#0a0a0a");

  const processed = await toProcessedLiquidMetal(gem);
  imageUrl = URL.createObjectURL(processed.pngBlob);
  const image = new Image();
  image.src = imageUrl;
  await image.decode();

  mount = new ShaderMount(
    host.value,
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
});

onBeforeUnmount(() => {
  mount?.dispose();
  if (imageUrl) URL.revokeObjectURL(imageUrl);
});
</script>

<template>
  <div v-if="!done" class="splash" aria-hidden="true">
    <div ref="host" class="shader" />
  </div>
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
  animation: splash-out 500ms var(--ease-out) 4200ms forwards;
}

.shader {
  width: min(420px, 62vw);
  aspect-ratio: 1;
}

@keyframes splash-out {
  to {
    opacity: 0;
    visibility: hidden;
  }
}
</style>
