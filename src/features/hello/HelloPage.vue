<script setup lang="ts">
import { computed, onMounted, useTemplateRef } from "vue";
import { Google } from "reicon-vue";
import gem from "../../assets/brand/gem.svg";
import Button from "../../ui/Button.vue";
import { useCover } from "../../ui/covers";
import { useHelloStore } from "./hello-store";

/** Comes once, at the first start. “Not now” is as good an answer as the other. */
const hello = useHelloStore();

// A modal, so that no key reaches the app behind it.
const page = useTemplateRef<HTMLDialogElement>("page");
useCover(page);
onMounted(() => page.value?.showModal());

function escape() {
  if (hello.isSigningIn) hello.cancel();
  else hello.skip();
}

/** The code as it is written in the browser: ABCD-EFGH. */
const shownCode = computed(() => {
  const clean = hello.code.replace(/[^a-zA-Z0-9]/g, "").toUpperCase();
  return clean.length === 8 ? `${clean.slice(0, 4)}-${clean.slice(4)}` : clean;
});
</script>

<template>
  <dialog ref="page" class="hello" aria-labelledby="hello-title" @cancel.prevent="escape">
    <div class="drag" data-tauri-drag-region />
    <div class="words">
      <span class="gem" :style="{ maskImage: `url(&quot;${gem}&quot;)` }" aria-hidden="true" />
      <h1 id="hello-title" class="title">Hi, I'm Vishnu.</h1>
      <p class="text">
        You know me from KrakenCode, and I'd really like to know you too. If you're up for it, sign in below.
      </p>
      <dl class="facts">
        <div>
          <dt>From Google</dt>
          <dd>Your name and email address, once, when you sign in</dd>
        </div>
        <div>
          <dt>For improvements</dt>
          <dd>Crash, performance and basic usage reports, if you leave them on in the settings</dd>
        </div>
        <div>
          <dt>Never</dt>
          <dd>Your code, your chats, your projects, or what you do in them</dd>
        </div>
      </dl>
      <div v-if="hello.isSigningIn" class="device" aria-live="polite">
        <template v-if="shownCode">
          <p class="code">{{ shownCode }}</p>
          <p class="hint">Check this code in your browser and approve it there to sign in.</p>
        </template>
        <p v-else class="hint">Opening the website in your browser…</p>
      </div>
      <div class="buttons">
        <template v-if="hello.isSigningIn">
          <Button @click="hello.cancel()">Cancel</Button>
          <span class="waiting" role="status"><span data-progress>Waiting for your approval…</span></span>
        </template>
        <template v-else>
          <Button variant="primary" autofocus @click="hello.signIn()">
            <Google :size="16" aria-hidden="true" />Continue with Google
          </Button>
          <Button @click="hello.skip()">Not now</Button>
        </template>
      </div>
      <p v-if="hello.problem" class="problem" role="alert">{{ hello.problem }}</p>
      <p v-else class="note">
        KrakenCode works just the same without signing in, and you can change this in the settings anytime.
      </p>
    </div>
  </dialog>
</template>

<style scoped>
.hello {
  display: grid;
  place-items: center;
  width: 100vw;
  max-width: none;
  height: 100vh;
  max-height: none;
  margin: 0;
  padding: var(--space-6);
  border: 0;
  background: var(--bg-root);
  color: var(--text-primary);
}

.hello::backdrop {
  background: var(--bg-root);
}

.drag {
  position: absolute;
  inset: 0 0 auto;
  height: var(--header-height);
}

.words {
  display: grid;
  justify-items: start;
  width: min(420px, 100%);
}

.gem {
  width: 64px;
  height: 64px;
  margin-left: -6px;
  background: var(--accent-text);
  mask: center / contain no-repeat;
}

.title {
  margin: var(--space-6) 0 0;
  font-size: var(--text-title);
  font-weight: 600;
  letter-spacing: -0.02em;
}

.text {
  margin: var(--space-2) 0 0;
  color: var(--text-secondary);
  line-height: 1.5;
  text-wrap: pretty;
}

.facts {
  display: grid;
  gap: var(--space-3);
  margin: var(--space-6) 0;
  font-size: var(--text-small);
  line-height: 1.5;
}

.facts dt {
  color: var(--text-tertiary);
}

.facts dd {
  margin: 0;
}

.device {
  display: grid;
  gap: var(--space-2);
  margin: 0 0 var(--space-4);
}

.code {
  margin: 0;
  padding: var(--space-2) var(--space-3);
  border: 1px solid var(--border-default);
  border-radius: var(--radius-medium);
  background: var(--bg-raised);
  color: var(--text-primary);
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
  font-size: 20px;
  letter-spacing: 0.14em;
  width: fit-content;
}

.hint {
  margin: 0;
  color: var(--text-secondary);
  font-size: var(--text-small);
  line-height: 1.5;
}

/* The same height while it waits. */
.buttons {
  display: flex;
  align-items: center;
  gap: var(--space-3);
  min-height: var(--control-size);
}

.waiting {
  color: var(--text-secondary);
  font-size: var(--text-small);
}

.note,
.problem {
  margin: var(--space-4) 0 0;
  font-size: 12px;
  line-height: 1.5;
}

.note {
  color: var(--text-tertiary);
}

.problem {
  color: var(--text-danger);
}

/* One after the other, so that the eye follows from the top. */
@media (prefers-reduced-motion: no-preference) {
  .words > * {
    animation: rise 320ms var(--ease-out) backwards;
  }

  .words > :nth-child(2) {
    animation-delay: 40ms;
  }

  .words > :nth-child(3) {
    animation-delay: 80ms;
  }

  .words > :nth-child(4) {
    animation-delay: 120ms;
  }

  .words > :nth-child(n + 5) {
    animation-delay: 160ms;
  }
}

@keyframes rise {
  from {
    opacity: 0;
    transform: translateY(8px);
  }
}
</style>
