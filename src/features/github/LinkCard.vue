<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, shallowRef, useTemplateRef, watch } from "vue";
import { shortAge } from "../../lib/age";
import type { GithubLink } from "../../ui/markdown/github-links";
import type { ItemDetails } from "../git/github-api";
import { problemText } from "./begin-chat";
import ItemMark from "./ItemMark.vue";
import { useLinksStore } from "./links-store";

/** What a link to GitHub is about, under the pointer. */
const { link, anchor } = defineProps<{ link: GithubLink; anchor: HTMLElement }>();
const emit = defineEmits<{ close: [] }>();

const KINDS = {
  pullRequest: "Pull request",
  issue: "Issue",
  commit: "Commit",
  run: "Run of GitHub Actions",
  file: "File",
  repository: "Repository",
};
const STATES = { open: "Open", draft: "Draft", merged: "Merged", closed: "Closed" };
const REVIEWS = { approved: "Approved", changesRequested: "Changes requested", needed: "Needs a review" };

const details = shallowRef<ItemDetails | null>(null);
const problem = shallowRef("");
const canAsk = link.kind === "pullRequest" || link.kind === "issue";
const isLooking = shallowRef(canAsk);
if (canAsk) {
  useLinksStore()
    .read(link)
    .then((found) => (details.value = found?.details ?? null))
    .catch((reason) => (problem.value = problemText(reason)))
    .finally(() => (isLooking.value = false));
}

const facts = computed(() => {
  const found = details.value;
  if (!found) return [];
  const pull = found.pullRequest;
  const count = (state: string) => pull?.checks.filter((check) => check.state === state).length ?? 0;
  const checks = count("failed")
    ? { text: `${count("failed")} failed`, tone: "bad" }
    : count("running")
      ? { text: "Checks running", tone: "warn" }
      : count("passed")
        ? { text: "Checks passed", tone: "good" }
        : null;
  const isOpen = found.state === "open" || found.state === "draft";
  return [
    { text: STATES[found.state], tone: "" },
    isOpen ? checks : null,
    isOpen && pull?.review ? { text: REVIEWS[pull.review], tone: "" } : null,
    pull ? { text: `+${found.additions} −${found.deletions}`, tone: "" } : null,
  ].filter((fact) => fact !== null);
});

const EDGE = 8;
const card = useTemplateRef<HTMLElement>("card");
const place = shallowRef({ left: 0, top: 0 });
function settle() {
  if (!card.value) return;
  // The first line of it, because a link can go over two.
  const line = anchor.getClientRects()[0] ?? anchor.getBoundingClientRect();
  const { offsetWidth, offsetHeight } = card.value;
  const above = line.top - offsetHeight - 6;
  place.value = {
    left: Math.max(EDGE, Math.min(line.left, window.innerWidth - offsetWidth - EDGE)),
    top: above >= EDGE ? above : line.bottom + 6,
  };
}
const close = () => emit("close");
onMounted(() => {
  settle();
  window.addEventListener("wheel", close, { capture: true, passive: true });
  window.addEventListener("keydown", close, { capture: true });
});
onBeforeUnmount(() => {
  window.removeEventListener("wheel", close, { capture: true });
  window.removeEventListener("keydown", close, { capture: true });
});
watch([details, isLooking], settle, { flush: "post" });
</script>

<template>
  <Teleport to="body">
    <div ref="card" class="card" role="tooltip" :style="{ left: `${place.left}px`, top: `${place.top}px` }">
      <p class="where">
        {{ link.repository }}
        <template v-if="link.number !== null && canAsk">#{{ link.number }}</template>
      </p>
      <template v-if="details">
        <p class="title">
          <ItemMark :item="details" /><span>{{ details.title }}</span>
        </p>
        <p class="facts">
          <span v-for="fact in facts" :key="fact.text" :class="fact.tone">{{ fact.text }}</span>
          <span>{{ details.author }}, {{ shortAge(Date.parse(details.updatedAt), Date.now()) }}</span>
        </p>
      </template>
      <div v-else-if="isLooking" class="waiting" aria-label="Asking GitHub" data-progress />
      <p v-else class="title">
        <span>{{ KINDS[link.kind] }}{{ link.kind === "commit" || link.kind === "file" ? ` ${link.label}` : "" }}</span>
      </p>
      <p v-if="problem" class="facts">{{ problem }}</p>
    </div>
  </Teleport>
</template>

<style scoped>
.card {
  position: fixed;
  z-index: 100;
  display: grid;
  gap: 4px;
  min-width: 200px;
  max-width: 360px;
  padding: var(--space-3);
  border-radius: var(--radius-large);
  background: var(--bg-raised);
  box-shadow: var(--shadow-overlay);
  font-size: var(--text-small);
  line-height: 1.4;
  pointer-events: none;
  animation: come 0.16s var(--ease-out);
}

.card p {
  margin: 0;
}

.where,
.facts {
  color: var(--text-tertiary);
  font-size: 12px;
}

.title {
  display: flex;
  gap: var(--space-2);
  font-weight: 600;
  overflow-wrap: anywhere;
}

.title :deep(svg) {
  margin-top: 1px;
}

.facts {
  display: flex;
  flex-wrap: wrap;
  gap: 0 var(--space-3);
  font-variant-numeric: tabular-nums;
}

.good {
  color: var(--text-success);
}

.warn {
  color: var(--text-warning);
}

.bad {
  color: var(--text-danger);
}

.waiting {
  width: 220px;
  height: 14px;
  margin-block: 3px;
  border-radius: 5px;
  background: var(--bg-selected);
  animation: wait 1.2s ease-in-out infinite alternate;
}

@keyframes come {
  from {
    opacity: 0;
  }
}

@keyframes wait {
  to {
    opacity: 0.4;
  }
}
</style>
