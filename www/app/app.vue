<template>
  <NuxtPage />
</template>

<style>
/* The Kraken theme, kept in step with src/styles/tokens.css. */
:root {
  color-scheme: dark;
  --bg-root: #020106;
  --bg-panel: #0a0812;
  --bg-raised: #1a1626;
  --bg-hover: #beb6ff0f;
  --bg-selected: #beb6ff1f;
  --text-primary: #ece9f7;
  --text-secondary: #a7a2c2;
  --text-tertiary: #928dad;
  --border-default: #beb6ff17;
  --border-strong: #beb6ff47;
  --accent: #bd195d;
  --accent-hover: #c81c63;
  --accent-text: #e07a9f;
  --text-danger: #ff95a5;
  --text-warning: #f2c57c;
  --font-mono: ui-monospace, 'SF Mono', SFMono-Regular, Menlo, Consolas, monospace;
  --gap: 6px;
  --radius: 16px;
  --pad: clamp(24px, 3.4vw, 52px);
  --ease: cubic-bezier(0.32, 0.72, 0, 1);

  /* The ink of the figures. Pink is the one bright stroke. */
  --hairline-plate: var(--bg-panel);
  --hairline-hi: #ee86ad;
  --hairline-edge: #8d86ad;
  --hairline-mid: #575073;
  --hairline-lo: #332e49;
  --hairline-stroke: 1;
}

* {
  box-sizing: border-box;
}

html {
  scroll-behavior: smooth;
}

body {
  margin: 0;
  background: var(--bg-root);
  color: var(--text-primary);
  font:
    400 16px/1.5 -apple-system,
    BlinkMacSystemFont,
    'Segoe UI',
    system-ui,
    sans-serif;
  -webkit-font-smoothing: antialiased;
}

h1,
h2,
h3,
p,
dl,
dd,
ul {
  margin: 0;
  padding: 0;
}

ul {
  list-style: none;
}

a {
  color: inherit;
  text-decoration: none;
}

:focus-visible {
  outline: 2px solid color-mix(in srgb, var(--accent-text) 70%, transparent);
  outline-offset: 2px;
}

/* A page is a wall of tiles with a thin gap between them. */
.wall {
  display: grid;
  grid-template-columns: repeat(6, minmax(0, 1fr));
  gap: var(--gap);
  padding: var(--gap);
}

.tile {
  position: relative;
  grid-column: span 6;
  min-width: 0;
  overflow: hidden;
  border-radius: var(--radius);
  background: var(--bg-panel);
}

/* The whole Kraken of the logo, without the square of the app icon that cuts it. */
.mark {
  display: block;
  flex: none;
  width: 26px;
  aspect-ratio: 1;
  background: #d31f6b;
  mask: url('/kraken.svg') center / 128% no-repeat;
}

/* The first words of a text are bright, and what explains them is not. */
.say {
  color: var(--text-secondary);
  text-wrap: pretty;
}

.say b {
  color: var(--text-primary);
  font-weight: 500;
}

.pill {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 8px;
  height: 42px;
  padding: 0 20px;
  border: 0;
  border-radius: 21px;
  background: var(--bg-selected);
  color: var(--text-primary);
  font: inherit;
  font-weight: 500;
  white-space: nowrap;
  cursor: pointer;
  transition: background-color 0.16s var(--ease);
}

.pill:hover:not(:disabled) {
  background: color-mix(in srgb, var(--text-primary) 20%, transparent);
}

.pill.main {
  background: var(--text-primary);
  color: var(--bg-root);
}

.pill.main:hover:not(:disabled) {
  background: #fff;
}

.pill:disabled {
  opacity: 0.55;
  cursor: default;
}

.link {
  color: var(--text-primary);
  text-decoration: underline;
  text-decoration-color: var(--border-strong);
  text-underline-offset: 3px;
}

.link:hover {
  text-decoration-color: currentColor;
}

.mono {
  font-family: var(--font-mono);
  font-size: 12px;
  font-variant-numeric: tabular-nums;
}

.problem {
  color: var(--text-danger);
}

@media (prefers-reduced-motion: reduce) {
  html {
    scroll-behavior: auto;
  }

  * {
    transition: none !important;
  }
}
</style>
