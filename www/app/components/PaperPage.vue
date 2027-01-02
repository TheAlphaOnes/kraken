<script setup lang="ts">
import { DOCS, LEGAL } from '../site'
import type { FigureName } from './HairlineFigure.vue'

/** A page to read: what it is about and its neighbours on the left, and the text on the right. */
const { title, intro, group, figure } = defineProps<{
  title: string
  intro: string
  group: 'docs' | 'legal'
  figure: FigureName
  /** When a legal page last changed. */
  date?: string
}>()

const pages = group === 'docs' ? DOCS : LEGAL
const name = `${title} · KrakenCode`
useHead({
  title: name,
  htmlAttrs: { lang: 'en' },
  meta: [
    { name: 'description', content: intro },
    { property: 'og:title', content: name },
    { property: 'og:description', content: intro },
  ],
  link: [{ rel: 'icon', type: 'image/png', href: '/icon.png' }],
})
</script>

<template>
  <div class="wall">
    <header class="tile top"><SiteNav /></header>
    <aside class="tile about">
      <nav :aria-label="group === 'docs' ? 'Docs' : 'Legal'">
        <NuxtLink v-for="page in pages" :key="page.to" :to="page.to">{{ page.label }}</NuxtLink>
      </nav>
      <HairlineFigure :name="figure" />
    </aside>
    <main class="tile paper">
      <h1>{{ title }}</h1>
      <p class="intro">{{ intro }}</p>
      <p v-if="date" class="mono date">Last changed {{ date }}</p>
      <slot />
    </main>
    <SiteFooter />
  </div>
</template>

<style scoped>
.top {
  padding: 14px 20px 14px var(--pad);
}

.about {
  position: sticky;
  top: var(--gap);
  grid-column: span 2;
  display: flex;
  flex-direction: column;
  justify-content: space-between;
  gap: 24px;
  align-self: start;
  height: calc(100svh - 2 * var(--gap));
  padding: var(--pad);
}

.about nav {
  display: grid;
  gap: 2px;
  margin-inline: -12px;
}

.about a {
  padding: 7px 12px;
  border-radius: 8px;
  color: var(--text-secondary);
  transition: background-color 0.16s var(--ease);
}

.about a:hover {
  background: var(--bg-hover);
}

.about a[aria-current='page'] {
  background: var(--bg-selected);
  color: var(--text-primary);
}

.about .figure {
  width: auto;
  margin-inline: calc(var(--pad) * -0.6);
}

.paper {
  grid-column: span 4;
  min-height: calc(100svh - 2 * var(--gap));
  padding: calc(var(--pad) * 1.2) var(--pad) calc(var(--pad) * 1.6);
}

/* A line of text stays short enough to read. */
.paper > :deep(*) {
  max-width: 43rem;
  margin-inline: auto;
}

h1 {
  font-size: clamp(30px, 2.9vw, 44px);
  font-weight: 500;
  letter-spacing: -0.03em;
  line-height: 1.1;
}

.intro {
  margin-top: 16px;
  color: var(--text-secondary);
  font-size: 20px;
  letter-spacing: -0.01em;
  line-height: 1.4;
  text-wrap: pretty;
}

.date {
  margin-top: 16px;
  color: var(--text-tertiary);
}

.paper :deep(h2) {
  margin-top: 48px;
  font-size: 20px;
  font-weight: 500;
  letter-spacing: -0.01em;
  scroll-margin-top: 24px;
}

.paper :deep(h2 ~ p),
.paper :deep(h2 ~ ul),
.paper :deep(h2 ~ ol) {
  margin-top: 12px;
  color: var(--text-secondary);
  text-wrap: pretty;
}

.paper :deep(ol) {
  padding: 0;
}

.paper :deep(:is(ul, ol) li) {
  margin-left: 1.2em;
  padding-left: 0.3em;
}

.paper :deep(ul li) {
  list-style: disc;
}

.paper :deep(li + li) {
  margin-top: 8px;
}

.paper :deep(li::marker) {
  color: var(--text-tertiary);
}

.paper :deep(b) {
  color: var(--text-primary);
  font-weight: 500;
}

.paper :deep(:is(p, li, td) a) {
  color: var(--text-primary);
  text-decoration: underline;
  text-decoration-color: var(--border-strong);
  text-underline-offset: 3px;
}

.paper :deep(:is(p, li, td) a:hover) {
  text-decoration-color: currentColor;
}

.paper :deep(:is(code, kbd)) {
  padding: 2px 6px;
  border-radius: 6px;
  background: var(--bg-selected);
  color: var(--text-primary);
  font-family: var(--font-mono);
  font-size: 0.84em;
  overflow-wrap: anywhere;
}

.paper :deep(.table) {
  margin-top: 16px;
  overflow-x: auto;
}

.paper :deep(table) {
  width: 100%;
  border-collapse: collapse;
  font-size: 15px;
}

.paper :deep(:is(td, th)) {
  padding: 10px 16px 10px 0;
  border-top: 1px solid var(--border-default);
  color: var(--text-secondary);
  font-weight: 400;
  text-align: left;
  vertical-align: top;
}

.paper :deep(thead th) {
  border-top: 0;
  color: var(--text-tertiary);
  font-size: 14px;
}

.paper :deep(tbody th) {
  color: var(--text-primary);
}

@media (max-width: 1000px) {
  .about,
  .paper {
    grid-column: span 6;
  }

  .about {
    position: relative;
    top: 0;
    height: auto;
    padding-block: 16px;
  }

  .about nav {
    display: flex;
    flex-wrap: wrap;
  }

  .about .figure {
    display: none;
  }
}
</style>
