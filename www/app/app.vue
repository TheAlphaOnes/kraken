<template>
  <NuxtPage />
</template>

<style>
/* Brand colors, kept in step with src/styles/tokens.css and the Kraken theme. */
:root {
  color-scheme: dark;
  --bg: #0a0d18;
  --text: #e8ebf5;
  --muted: #a6a9c2;
  --faint: #8487a3;
  --accent: #d31f6b;
  --accent-hover: #da2a74;
  --accent-text: #f07ba6;
  --danger: #ff95a5;
  --warning: #f2c57c;
  --raised: #1c1c2a;
  --border: rgba(157, 161, 211, 0.28);
  --border-strong: rgba(157, 161, 211, 0.5);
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
</style>
