<script setup lang="ts">
import { storeToRefs } from "pinia";
import { computed, nextTick, onBeforeUnmount, onMounted, shallowRef, useTemplateRef, watch } from "vue";
import { ArrowLeft, ArrowRight, ArrowUpRight, Refresh } from "reicon-vue";
import { hasMainModifier, isMac, shortcutLabel } from "../../lib/platform";
import { useSettingsStore } from "../../lib/settings";
import { isCovered } from "../../ui/covers";
import IconButton from "../../ui/IconButton.vue";
import WelcomeBanner from "../../ui/WelcomeBanner.vue";
import { useProjectStore } from "../project/project-store";
import { shortAddress, toAddress } from "./address";
import { webApi } from "./api";
import { useWebStore } from "./web-store";

const LOOK_EVERY = 1000;

const store = useWebStore();
const settings = useSettingsStore();
const { active, isShown, pressed } = storeToRefs(store);
const { openPath } = storeToRefs(useProjectStore());

const room = useTemplateRef<HTMLElement>("room");
const field = useTemplateRef<HTMLInputElement>("field");
const typed = shallowRef("");
const isTyping = shallowRef(false);
/** Of a button here, and not of the page. */
const failure = shallowRef<string | null>(null);

const hasPage = computed(() => !!active.value?.url);
const message = computed(() => active.value?.problem ?? failure.value);

async function toField() {
  await webApi.focus(null).catch(tell);
  await nextTick();
  field.value?.focus();
  field.value?.select();
}
const tell = (reason: unknown) => void (failure.value = String(reason));

// What the user types stays, also when the page goes on meanwhile.
watch(
  () => [active.value?.id, active.value?.url] as const,
  ([id, url], before) => {
    if (id !== before?.[0]) isTyping.value = false;
    if (!isTyping.value) typed.value = url ?? "";
  },
  { immediate: true },
);
watch(
  () => active.value?.id,
  (id) => {
    failure.value = null;
    if (!id) return;
    if (hasPage.value) void store.load(id);
    else void toField();
  },
);

function enter() {
  const url = toAddress(typed.value, settings.webSearch);
  if (!url) return;
  isTyping.value = false;
  typed.value = url;
  field.value?.blur();
  isEntering = true;
  if (!active.value) store.create(url);
  else void store.go(active.value.id, url);
}

function giveUp() {
  isTyping.value = false;
  typed.value = active.value?.url ?? "";
  field.value?.blur();
  if (placed && active.value) webApi.focus(active.value.id).catch(tell);
}

/** The same keys, pressed in the app or in the page. */
function handleKey(code: string): boolean {
  const id = active.value?.id;
  if (code === "KeyL") void toField();
  else if (code === "KeyT") store.create();
  else if (code === "KeyR" && id) void store.step(id, "reload");
  else if (code === "KeyW") {
    if (id) store.close(id).catch(tell);
  } else if (code === "BracketLeft" && id) void store.step(id, "back");
  else if (code === "BracketRight" && id) void store.step(id, "forward");
  else return false;
  return true;
}

function handleShortcut(event: KeyboardEvent) {
  if (!hasMainModifier(event) || event.altKey || event.shiftKey || !isShown.value) return;
  if (!handleKey(event.code)) return;
  event.preventDefault();
  event.stopPropagation();
}

watch(pressed, (key) => {
  if (!key || !isShown.value || handleKey(key.code)) return;
  // The rest is for the whole app, such as another view.
  const main = isMac ? { metaKey: true } : { ctrlKey: true };
  window.dispatchEvent(new KeyboardEvent("keydown", { code: key.code, bubbles: true, cancelable: true, ...main }));
});

/** What Rust was told last, or empty when no page shows. */
let placed = "";
let last = "";
let frame = 0;
let isAsking = false;
/** After an address, the keys are for the page. */
let isEntering = false;

/** The page lies above the app, so it has to follow its place here: a sidebar that opens, the window, a menu. */
function follow() {
  frame = requestAnimationFrame(follow);
  if (isAsking || !room.value) return;
  const page = active.value;
  const box = room.value.getBoundingClientRect();
  const isWanted = isShown.value && page?.url && !page.problem && box.width > 0 && !isCovered(box);
  const next = isWanted ? [page.id, box.x, box.y, box.width, box.height].join(" ") : "";
  // The view slides in. The page comes when it is there, and then stays with it.
  const isStill = next === last;
  last = next;
  if (next === placed || (!placed && !isStill)) return;
  isAsking = true;
  const { x, y, width, height } = box;
  const asked = isWanted
    ? store.load(page.id).then(() => {
        if (isShown.value) return webApi.show(page.id, { x, y, width, height });
      })
    : webApi.hideAll();
  asked
    .then(() => {
      placed = next;
      if (!isWanted || !isEntering) return;
      isEntering = false;
      if (!isTyping.value) return webApi.focus(page.id);
    })
    .catch(tell)
    .finally(() => (isAsking = false));
}

let timer: number | undefined;
onMounted(() => {
  window.addEventListener("keydown", handleShortcut, { capture: true });
  frame = requestAnimationFrame(follow);
  timer = window.setInterval(() => isShown.value && active.value && void store.look(active.value.id), LOOK_EVERY);
  if (!hasPage.value) void toField();
});
onBeforeUnmount(() => {
  window.removeEventListener("keydown", handleShortcut, { capture: true });
  cancelAnimationFrame(frame);
  window.clearInterval(timer);
});
</script>

<template>
  <section class="web" aria-label="Web">
    <header class="bar">
      <IconButton
        small
        :icon="ArrowLeft"
        label="Back"
        :shortcut="shortcutLabel('[')"
        :disabled="!active?.canGoBack"
        @click="active && store.step(active.id, 'back')"
      />
      <IconButton
        small
        :icon="ArrowRight"
        label="Forward"
        :shortcut="shortcutLabel(']')"
        :disabled="!active?.canGoForward"
        @click="active && store.step(active.id, 'forward')"
      />
      <IconButton
        small
        :icon="Refresh"
        label="Reload"
        :shortcut="shortcutLabel('R')"
        :disabled="!hasPage"
        @click="active && store.step(active.id, 'reload')"
      />
      <form class="address" @submit.prevent="enter">
        <input
          ref="field"
          v-model="typed"
          type="text"
          class="field"
          :title="shortcutLabel('L')"
          aria-label="Address"
          placeholder="Search or enter an address"
          autocomplete="off"
          autocapitalize="off"
          spellcheck="false"
          :disabled="!openPath"
          @focus="field?.select()"
          @input="isTyping = true"
          @keydown.esc.stop="giveUp"
        />
      </form>
      <IconButton
        small
        :icon="ArrowUpRight"
        label="Open in your browser"
        :disabled="!hasPage"
        @click="active && webApi.openOutside(active.url).catch(tell)"
      />
      <span v-if="active?.isLoading" class="progress" role="progressbar" aria-label="Loading" data-progress />
    </header>
    <div ref="room" class="room">
      <p v-if="message" class="problem" role="alert">
        <strong v-if="active?.url">{{ shortAddress(active.url) }}</strong>
        {{ message }}
      </p>
      <WelcomeBanner v-else-if="!hasPage" />
    </div>
  </section>
</template>

<style scoped>
.web {
  display: flex;
  flex-direction: column;
  height: 100%;
  /* The page would cover the bottom bar. */
  padding-bottom: var(--bottom-bar-clearance);
}

.bar {
  position: relative;
  display: flex;
  flex: none;
  align-items: center;
  gap: var(--space-1);
  height: var(--header-height);
  padding-inline: var(--space-2);
}

.address {
  flex: 1;
  min-width: 0;
  margin-inline: var(--space-1);
}

.field {
  width: 100%;
  height: 28px;
  padding-inline: var(--space-3);
  border: 0;
  border-radius: var(--radius-small);
  outline: none;
  background: var(--bg-hover);
  color: var(--text-secondary);
  font: inherit;
  font-size: var(--text-small);
  text-overflow: ellipsis;
}

.field:focus {
  background: var(--bg-selected);
  color: var(--text-primary);
}

.field::placeholder {
  color: var(--text-tertiary);
}

.progress {
  position: absolute;
  inset: auto 0 0;
  height: 2px;
  overflow: hidden;
}

.progress::after {
  content: "";
  position: absolute;
  inset: 0;
  width: 30%;
  background: var(--accent);
  animation: pass 1.2s linear infinite;
}

@keyframes pass {
  from {
    transform: translateX(-100%);
  }
  to {
    transform: translateX(334%);
  }
}

.room {
  display: grid;
  flex: 1;
  place-items: center;
  min-height: 0;
}

.problem {
  display: grid;
  gap: var(--space-1);
  max-width: 420px;
  margin: 0;
  padding: var(--space-4);
  color: var(--text-secondary);
  font-size: var(--text-small);
  text-align: center;
  overflow-wrap: anywhere;
}

.problem strong {
  color: var(--text-primary);
  font-weight: 500;
}
</style>
