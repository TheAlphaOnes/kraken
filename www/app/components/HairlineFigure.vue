<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, useTemplateRef, watch } from 'vue'

/** A line drawing that answers the pointer. Its unseen pointer shows once what it does, or always with `loops`. */
const { name, data, landed, loops } = defineProps<{
  name: FigureName
  /** What the ledger draws. */
  data?: { days: string[]; rows: { name: string; counts: number[] }[] }
  /** The dock: the sign-in was approved. */
  landed?: boolean
  loops?: boolean
}>()

const stage = useTemplateRef<HTMLElement>('stage')
/** What is under the pointer, in a few letters. */
const read = ref('')
const means = ref('')
const failed = ref(false)
let handle: { destroy: () => void; land?: (isIn: boolean) => void } | undefined
let tour: { stop: () => void } | undefined
let watcher: IntersectionObserver | undefined
let isGone = false

async function draw() {
  try {
    const [{ HL }, { default: figure }] = await Promise.all([import('../figures/kernel'), FIGURES[name]()])
    const host = stage.value
    if (!host || isGone) return
    clear()
    HL.inject(document)
    means.value = figure.means
    const svg = HL.mk('svg', { viewBox: '0 0 400 320', 'aria-hidden': 'true' }, host)
    const reader = {
      set textContent(text: string) {
        read.value = text === 'rest' ? '' : text
      },
    }
    handle = figure.mount({ stage: host, svg, read: reader, data }, figure.range[1])
    handle?.land?.(landed === true)
    watcher = new IntersectionObserver(
      ([entry]) => {
        if (!entry?.isIntersecting || tour) return
        tour = HL.tour(host, figure.tour, (stop: number) => {
          if (!loops && stop === figure.tour.length - 1) tour?.stop()
        })
      },
      { threshold: 0.6 },
    )
    watcher.observe(host)
  } catch (reason) {
    console.error(`Could not draw the figure “${name}”.`, reason)
    failed.value = true
  }
}

function clear() {
  watcher?.disconnect()
  tour?.stop()
  tour = undefined
  handle?.destroy()
  handle = undefined
  stage.value?.replaceChildren()
}

onMounted(draw)
watch(() => data, draw)
watch(
  () => landed,
  (isIn) => handle?.land?.(isIn === true),
)
onBeforeUnmount(() => {
  isGone = true
  clear()
})
</script>

<script lang="ts">
/** Each comes only with the page that shows it. */
const FIGURES = {
  kraken: () => import('../figures/kraken'),
  plan: () => import('../figures/plan'),
  drawers: () => import('../figures/drawers'),
  sheets: () => import('../figures/sheets'),
  cloche: () => import('../figures/cloche'),
  dock: () => import('../figures/dock'),
  ledger: () => import('../figures/ledger'),
  keys: () => import('../figures/keys'),
  balance: () => import('../figures/balance'),
}
export type FigureName = keyof typeof FIGURES
</script>

<template>
  <div v-if="!failed" class="figure">
    <div ref="stage" :data-hairline="name" role="img" :aria-label="means" />
    <span class="read mono" aria-hidden="true">{{ read }}</span>
  </div>
</template>

<style scoped>
.figure {
  position: relative;
  width: 100%;
}

.read {
  position: absolute;
  inset: auto 0 2%;
  color: var(--accent-text);
  text-align: center;
  pointer-events: none;
}
</style>
