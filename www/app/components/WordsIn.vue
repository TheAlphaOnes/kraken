<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, useTemplateRef } from 'vue'

/** A text whose words come in one after the other, once, when the visitor gets to it. It is always in the page. */
const { title, text } = defineProps<{ title: string; text: string }>()

const words = (value: string) => value.split(' ')
const bright = words(title)

const place = useTemplateRef<HTMLElement>('place')
const waits = ref(false)
let watcher: IntersectionObserver | undefined

onMounted(() => {
  const element = place.value
  // What can be seen already stays, or it would blink.
  if (!element || matchMedia('(prefers-reduced-motion: reduce)').matches) return
  if (element.getBoundingClientRect().top < innerHeight) return
  waits.value = true
  watcher = new IntersectionObserver(
    ([entry]) => {
      if (!entry?.isIntersecting) return
      waits.value = false
      watcher?.disconnect()
    },
    { rootMargin: '0px 0px -12% 0px' },
  )
  watcher.observe(element)
})
onBeforeUnmount(() => watcher?.disconnect())
</script>

<template>
  <p ref="place" class="say" :class="{ waits }">
    <b
      ><template v-for="(word, i) in bright" :key="i"
        ><span :style="{ '--i': i }">{{ word }}</span
        >{{ ' ' }}</template
      ></b
    ><template v-for="(word, i) in words(text)" :key="i"
      ><span :style="{ '--i': bright.length + i }">{{ word }}</span
      >{{ ' ' }}</template
    >
  </p>
</template>

<style scoped>
span {
  display: inline-block;
  transition:
    opacity 0.36s var(--ease),
    translate 0.36s var(--ease),
    filter 0.36s var(--ease);
  transition-delay: calc(var(--i) * 18ms);
}

.waits span {
  opacity: 0;
  translate: 0 0.4em;
  filter: blur(4px);
  transition: none;
}
</style>
