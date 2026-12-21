<script setup lang="ts">
import { onMounted, shallowRef } from "vue";
import logo from "../assets/brand/splash.png";
import { isMotionOff } from "../ui/motion";

/** Shown once per launch, not again on every hot reload. */
const KEY = "kraken-splash-at";
const last = Number(sessionStorage.getItem(KEY) ?? 0);
const skip = Date.now() - last < 10_000;
if (!skip) sessionStorage.setItem(KEY, String(Date.now()));

const done = shallowRef(skip);
const motionOff = isMotionOff();

onMounted(() => {
  if (skip) return;
  window.setTimeout(() => (done.value = true), motionOff ? 500 : 1900);
});
</script>

<template>
  <div v-if="!done" class="splash" aria-hidden="true">
    <span class="glow" />
    <img class="logo" :src="logo" alt="" draggable="false" />
    <p class="word">KrakenCode</p>
  </div>
</template>

<style scoped>
.splash {
  position: fixed;
  inset: 0;
  z-index: 100;
  display: grid;
  place-content: center;
  justify-items: center;
  gap: 20px;
  background: var(--bg-root);
  animation: splash-out 420ms var(--ease-out) 1480ms forwards;
}

.glow {
  position: absolute;
  width: 420px;
  height: 420px;
  border-radius: 50%;
  background: radial-gradient(circle, rgba(157, 124, 216, 0.22), transparent 65%);
  animation: splash-glow 1200ms var(--ease-out) both;
}

.logo {
  position: relative;
  width: 190px;
  max-width: 45vw;
  filter: drop-shadow(0 0 36px rgba(157, 124, 216, 0.35));
  animation: splash-logo 900ms cubic-bezier(0.2, 0.8, 0.2, 1) both;
}

.word {
  position: relative;
  margin: 0;
  color: var(--text-primary);
  font-size: 18px;
  font-weight: 600;
  letter-spacing: 0.22em;
  text-transform: uppercase;
  animation: splash-word 700ms var(--ease-out) 520ms both;
}

@keyframes splash-logo {
  from {
    opacity: 0;
    transform: scale(0.62) rotate(-7deg);
  }
  to {
    opacity: 1;
    transform: scale(1) rotate(0deg);
  }
}

@keyframes splash-word {
  from {
    opacity: 0;
    transform: translateY(10px);
  }
  to {
    opacity: 1;
    transform: none;
  }
}

@keyframes splash-glow {
  from {
    opacity: 0;
    transform: scale(0.7);
  }
  to {
    opacity: 1;
    transform: scale(1);
  }
}

@keyframes splash-out {
  to {
    opacity: 0;
    visibility: hidden;
  }
}
</style>
