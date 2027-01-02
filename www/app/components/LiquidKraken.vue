<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, useTemplateRef } from 'vue'

/** The Kraken of the logo in liquid metal. It stands still while nobody sees it, and for who wants no movement. */
const host = useTemplateRef<HTMLDivElement>('host')
const failed = ref(false)
let dispose: (() => void) | undefined
let isGone = false

onMounted(async () => {
  try {
    const {
      LiquidMetalShapes,
      ShaderFitOptions,
      ShaderMount,
      getShaderColorFromString,
      liquidMetalFragmentShader,
      toProcessedLiquidMetal,
    } = await import('@paper-design/shaders')
    const processed = await toProcessedLiquidMetal('/kraken.svg')
    const imageUrl = URL.createObjectURL(processed.pngBlob)
    const image = new Image()
    image.src = imageUrl
    await image.decode()
    if (!host.value || isGone) return URL.revokeObjectURL(imageUrl)
    const mount = new ShaderMount(
      host.value,
      liquidMetalFragmentShader,
      {
        u_colorBack: getShaderColorFromString('#0a0812'),
        // The accent is the light that moves over the metal.
        u_colorTint: getShaderColorFromString('#d31f6b'),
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
        u_scale: 0.86,
        u_rotation: 0,
        u_offsetX: 0,
        u_offsetY: 0,
        u_originX: 0.5,
        u_originY: 0.5,
        u_worldWidth: 0,
        u_worldHeight: 0,
      },
      { alpha: true, premultipliedAlpha: false },
      0,
      2400,
      undefined,
      undefined,
      ['u_image'],
    )
    const still = matchMedia('(prefers-reduced-motion: reduce)').matches
    const watcher = new IntersectionObserver(([entry]) => mount.setSpeed(entry?.isIntersecting && !still ? 1 : 0))
    watcher.observe(host.value)
    dispose = () => {
      watcher.disconnect()
      mount.dispose()
      URL.revokeObjectURL(imageUrl)
    }
  } catch (reason) {
    console.error('Could not draw the liquid metal Kraken.', reason)
    failed.value = true
  }
})

onBeforeUnmount(() => {
  isGone = true
  dispose?.()
})
</script>

<template>
  <div v-if="!failed" ref="host" class="kraken" aria-hidden="true" />
  <img v-else class="kraken still" src="/kraken.svg" alt="" />
</template>

<style scoped>
.kraken {
  width: 100%;
  aspect-ratio: 1;
}

.still {
  filter: brightness(0) invert(1);
  opacity: 0.9;
}
</style>
