<script setup lang="ts">
useHead({
  title: 'KrakenCode: build software that you know and trust',
  meta: [
    {
      name: 'description',
      content:
        'One harness for controlled software development. Work out the system with your agents, then let them build it, with every change in view.',
    },
  ],
  link: [{ rel: 'icon', type: 'image/png', href: '/icon.png' }],
})
</script>

<template>
  <main>
    <p class="mark">KrakenCode</p>
    <h1>Build software that you know and trust.</h1>
    <p class="about">
      One harness for controlled software development. Work out the system with your agents, then let them build
      it, and keep every change in view.
    </p>
    <a class="link" href="https://github.com/TheAlphaOnes/kraken">See it on GitHub</a>
  </main>
</template>

<style>
/* Brand colors, kept in step with src/styles/tokens.css and the Kraken theme. */
:root {
  color-scheme: dark;
  --bg: #0a0d18;
  --text: #e8ebf5;
  --muted: #a6a9c2;
  --accent: #d31f6b;
  --accent-text: #f07ba6;
}

* {
  box-sizing: border-box;
}

html,
body {
  margin: 0;
  background: var(--bg);
  color: var(--text);
  font-family:
    -apple-system, BlinkMacSystemFont, 'Segoe UI', Inter, Roboto, Helvetica, Arial, sans-serif;
  -webkit-font-smoothing: antialiased;
}

main {
  min-height: 100dvh;
  max-width: 640px;
  margin: 0 auto;
  padding: 32px;
  display: flex;
  flex-direction: column;
  justify-content: center;
  align-items: flex-start;
  gap: 16px;
}

.mark {
  margin: 0;
  display: inline-flex;
  align-items: center;
  gap: 8px;
  font-size: 14px;
  font-weight: 600;
  letter-spacing: 0.01em;
  color: var(--muted);
}

.mark::before {
  content: '';
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: var(--accent);
}

h1 {
  margin: 0;
  font-size: clamp(32px, 6vw, 48px);
  line-height: 1.1;
  letter-spacing: -0.02em;
  font-weight: 650;
}

.about {
  margin: 0;
  max-width: 46ch;
  font-size: 18px;
  line-height: 1.55;
  color: var(--muted);
}

.link {
  margin-top: 8px;
  color: var(--accent-text);
  font-size: 15px;
  text-decoration: none;
  border-bottom: 1px solid transparent;
}

.link:hover,
.link:focus-visible {
  border-bottom-color: currentColor;
  outline: none;
}
</style>
