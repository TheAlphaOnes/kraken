<script setup lang="ts">
import { nextTick, shallowRef, useId, useTemplateRef } from "vue";
import Button from "../../ui/Button.vue";
import { useProjectStore } from "../project/project-store";
import { githubOf, type MergeMethod, type PullRequest } from "./github-api";
import { useGithubStore } from "./github-store";
import { usePublishStore } from "./publish-store";

/** How the pull request is merged. It stands in the card of the pull request. */
const { pullRequest } = defineProps<{ pullRequest: PullRequest }>();
const emit = defineEmits<{ merged: []; back: [] }>();

const { folder } = useProjectStore();
const github = useGithubStore();
const { textOf } = usePublishStore();
const name = useId();
const root = useTemplateRef<HTMLElement>("root");

const METHODS: Record<MergeMethod, { label: string; about: string }> = {
  squash: { label: "As one commit", about: "Joins all commits of the branch" },
  merge: { label: "With all commits", about: "Keeps each one and adds a merge commit" },
  rebase: { label: "Commits on top", about: "Keeps each one, without a merge commit" },
};
const allowed = shallowRef<MergeMethod[] | null>(null);
const method = shallowRef<MergeMethod>("squash");
const problem = shallowRef("");
const isMerging = shallowRef(false);

async function begin() {
  if (!folder) return;
  try {
    allowed.value = await githubOf(folder).methods();
    method.value = allowed.value[0] ?? "squash";
    await nextTick();
    root.value?.querySelector<HTMLElement>("input:checked")?.focus();
  } catch (reason) {
    problem.value = textOf(reason);
  }
}
void begin();

async function merge() {
  if (!folder || isMerging.value || !allowed.value?.length) return;
  isMerging.value = true;
  problem.value = "";
  try {
    await githubOf(folder).merge(pullRequest.number, method.value, pullRequest.commit, pullRequest.isBlocked);
    void github.look();
    emit("merged");
  } catch (reason) {
    problem.value = textOf(reason);
  } finally {
    isMerging.value = false;
  }
}
</script>

<template>
  <form ref="root" class="merge" @submit.prevent="merge" @keydown.esc.stop.prevent="emit('back')">
    <p v-if="!allowed && !problem" class="note" role="status">Asking GitHub how it can be merged…</p>
    <fieldset v-if="allowed" class="methods" aria-label="How to merge">
      <label v-for="option in allowed" :key="option" class="method">
        <input v-model="method" class="input" type="radio" :name="name" :value="option" />
        <span class="mark" aria-hidden="true" />
        <span>
          <span class="label">{{ METHODS[option].label }}</span>
          <span class="about">{{ METHODS[option].about }}</span>
        </span>
      </label>
    </fieldset>
    <p v-if="problem" class="note problem" role="alert">{{ problem }}</p>
    <p v-else-if="allowed" class="note">
      {{
        pullRequest.isBlocked
          ? "GitHub merges it as soon as the checks and reviews that it needs are there."
          : "You cannot undo it here. The branch stays."
      }}
    </p>
    <div class="actions">
      <Button @click="emit('back')">Back</Button>
      <Button type="submit" variant="primary" :disabled="isMerging || !allowed?.length">
        {{
          isMerging ? "Merging…" : pullRequest.isBlocked ? "Merge when it is ready" : `Merge into ${pullRequest.base}`
        }}
      </Button>
    </div>
  </form>
</template>

<style scoped>
.methods {
  min-width: 0;
  margin: 0;
  padding: 0;
  border: 0;
}

.method {
  position: relative;
  display: flex;
  gap: var(--space-3);
  padding: var(--space-2);
  border-radius: var(--radius-medium);
  transition: background-color var(--duration-fast) var(--ease-out);
}

.method:hover {
  background: var(--bg-hover);
}

.method:has(:focus-visible) {
  background: var(--bg-hover);
}

.input {
  position: absolute;
  inset: 0;
  margin: 0;
  opacity: 0;
}

.mark {
  flex: none;
  width: 14px;
  height: 14px;
  margin-top: 2px;
  border: 1px solid var(--border-strong);
  border-radius: 50%;
  transition: border var(--duration-fast) var(--ease-out);
}

.input:checked + .mark {
  border: 4px solid var(--accent);
}

.label,
.about {
  display: block;
}

.label {
  color: var(--text-primary);
}

.about,
.note {
  color: var(--text-tertiary);
  font-size: 12px;
  line-height: 17px;
}

.note {
  margin: 0;
  padding: var(--space-2);
}

.problem {
  color: var(--text-danger);
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.actions {
  display: flex;
  justify-content: space-between;
  padding: var(--space-1);
}
</style>
