<script setup lang="ts">
import { storeToRefs } from "pinia";
import { computed, shallowRef, useTemplateRef, watch } from "vue";
import { shortAge } from "../../lib/age";
import Button from "../../ui/Button.vue";
import { usePopup } from "../../ui/use-popup";
import type { Commit } from "../project/git-api";
import { useGitStore } from "../project/git-store";
import { useProjectStore } from "../project/project-store";
import { useGithubStore } from "./github-store";
import JoinStep from "./JoinStep.vue";
import { nextAction } from "./next-step";
import { publishOf, type Sync, type Way } from "./publish-api";
import { usePublishStore } from "./publish-store";
import PushStep from "./PushStep.vue";
import { useSyncStore } from "./sync-store";

/** How many commits only this computer or only the server has. It opens them, with the button that sends or gets them. */
const { sync } = defineProps<{ sync: Sync }>();
const emit = defineEmits<{ show: [commit: Commit]; close: [] }>();

const { folder } = storeToRefs(useProjectStore());
const { head } = storeToRefs(useGitStore());
const { isUnreachable } = storeToRefs(useSyncStore());
const { hub } = storeToRefs(useGithubStore());
const publish = usePublishStore();
const { work } = storeToRefs(publish);

const root = useTemplateRef<HTMLElement>("root");
const { isOpen, open, leave, handleFocusOut } = usePopup(root, () => emit("close"));

const text = computed(() =>
  [sync.ahead && `${sync.ahead} to push`, sync.behind && `${sync.behind} to pull`].filter(Boolean).join(", "),
);

/** The files that are not committed do not matter here. A merge that stopped is finished in the changes. */
const next = computed(() =>
  sync.unfinished
    ? null
    : nextAction(
        { head: head.value, sync, hub: hub.value, picked: 0, hasMessage: false, isUnreachable: isUnreachable.value },
        false,
      ),
);

const commits = shallowRef<Commit[]>([]);
const problem = shallowRef("");
async function look() {
  const place = folder.value;
  if (!place || !isOpen.value) return;
  problem.value = "";
  try {
    const found = await publishOf(place).unpushed();
    if (place === folder.value) commits.value = found;
  } catch (reason) {
    problem.value = publish.textOf(reason);
  }
}
watch(() => sync, look);

/** Waits for a yes, because it goes to the main branch, or for the way to bring both sides together. */
const step = shallowRef<"push" | "join" | null>(null);

function show() {
  step.value = null;
  open();
  void look();
}

function start() {
  if (next.value?.id === "join") step.value = "join";
  else if (next.value?.id === "pull") void run(publish.pull());
  else if (head.value?.branch === sync.defaultBranch) step.value = "push";
  else void run(publish.push());
}

async function run(work: Promise<boolean>) {
  step.value = null;
  // What went wrong stays in view. After a push alone, there is nothing left to show.
  if ((await work) && isOpen.value) leave();
}
const join = (way: Way) => run(publish.join(way));
</script>

<template>
  <div v-if="text" ref="root" class="picker" @focusout="handleFocusOut" @keydown.esc.prevent="leave">
    <button
      type="button"
      class="quiet"
      :aria-label="`Commits: ${text}`"
      :aria-expanded="isOpen"
      :title="`Commits: ${text}`"
      @click="isOpen ? leave() : show()"
    >
      {{ text }}
    </button>
    <Transition name="menu">
      <section v-if="isOpen" class="menu" aria-label="Commits that are not on both sides">
        <PushStep
          v-if="step === 'push'"
          class="step"
          :branch="head?.branch ?? ''"
          message=""
          @push="(branch) => run(publish.push(branch))"
          @back="step = null"
        />
        <JoinStep
          v-else-if="step === 'join'"
          class="step"
          :branch="head?.branch ?? ''"
          :sync="sync"
          @join="join"
          @back="step = null"
        />
        <template v-else>
          <ul v-if="commits.length > 0" class="commits">
            <li v-for="commit in commits" :key="commit.name">
              <button
                type="button"
                class="commit"
                :title="`${commit.subject}\n${commit.author}, ${commit.name.slice(0, 7)}`"
                @click="(leave(), emit('show', commit))"
              >
                <span class="name">{{ commit.subject }}</span>
                <span class="age">{{ shortAge(commit.time, Date.now()) }}</span>
              </button>
            </li>
          </ul>
          <p v-if="sync.behind > 0" class="note">
            {{ sync.behind === 1 ? "1 new commit" : `${sync.behind} new commits` }} on the server.
          </p>
          <p v-if="problem || work.problem" class="note problem" role="alert">{{ problem || work.problem }}</p>
          <div v-if="next || work.doing" class="actions">
            <Button v-if="work.doing && work.canStop && !work.isStopping" @click="publish.stop()">Stop</Button>
            <Button variant="primary" class="main" :disabled="work.doing !== null || !!next?.reason" @click="start">
              <span v-if="work.doing" data-progress>{{ work.isStopping ? "Stopping…" : work.doing }}</span>
              <template v-else>{{ next?.label }}</template>
            </Button>
          </div>
          <p v-if="next?.reason && !work.doing" class="note">{{ next.reason }}.</p>
        </template>
      </section>
    </Transition>
  </div>
</template>

<style scoped src="../../ui/picker-menu.css"></style>
<style scoped>
.picker {
  flex: none;
}

.menu {
  left: 0;
  width: 300px;
  transform-origin: bottom left;
}

.commits {
  max-height: 260px;
  margin: 0;
  padding: 0;
  overflow-y: auto;
  overscroll-behavior: contain;
  list-style: none;
}

.commit {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  width: 100%;
  height: var(--control-size);
  padding-inline: var(--space-2);
  border: 0;
  border-radius: var(--radius-medium);
  background: none;
  color: var(--text-secondary);
  font: inherit;
  text-align: left;
}

.commit:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.age {
  flex: none;
  margin-left: auto;
  color: var(--text-tertiary);
  font-size: 12px;
}

.note {
  padding-block: var(--space-2) var(--space-1);
}

.problem {
  max-height: 120px;
  overflow-y: auto;
  color: var(--text-danger);
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.actions {
  display: flex;
  gap: var(--space-1);
  padding: var(--space-1);
}

.main {
  flex: 1;
}

.step {
  padding: var(--space-2);
}
</style>
