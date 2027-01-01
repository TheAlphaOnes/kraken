<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from 'vue'

useHead({
  title: 'KrakenCode',
  meta: [{ name: 'description', content: 'KrakenCode: build software that you know and trust.' }],
  link: [{ rel: 'icon', type: 'image/png', href: '/icon.png' }],
})

const host = ref<HTMLDivElement | null>(null)
const failed = ref(false)
let dispose: (() => void) | undefined

onMounted(async () => {
  if (!host.value) return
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
    if (!host.value) {
      URL.revokeObjectURL(imageUrl)
      return
    }

    const mount = new ShaderMount(
      host.value,
      liquidMetalFragmentShader,
      {
        u_colorBack: getShaderColorFromString('#0a0d18'),
        u_colorTint: getShaderColorFromString('#e8ebf5'),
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
      ['u_image'],
    )

    // The accent is the light that moves over the metal.
    mount.setUniforms({ u_colorTint: getShaderColorFromString('#d31f6b') })

    dispose = () => {
      mount.dispose()
      URL.revokeObjectURL(imageUrl)
    }
  } catch (reason) {
    console.error('Could not draw the liquid metal Kraken.', reason)
    failed.value = true
  }
})

onBeforeUnmount(() => dispose?.())
</script>

<template>
  <main>
    <div v-if="!failed" ref="host" class="kraken" aria-hidden="true" />
    <img v-else class="still" src="/kraken.svg" alt="KrakenCode" />
  </main>
</template>

<style scoped>
main {
  display: grid;
  place-items: center;
  min-height: 100dvh;
  overflow: hidden;
}

.kraken {
  width: min(780px, 88vmin);
  aspect-ratio: 1;
}

.still {
  width: min(420px, 60vmin);
  filter: brightness(0) invert(1);
  opacity: 0.9;
}
</style>
