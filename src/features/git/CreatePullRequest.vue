<script setup lang="ts">
import { computed, reactive, shallowRef } from "vue";
import { PenSparkle } from "reicon-vue";
import { useSettingsStore } from "../../lib/settings";
import ConfirmDialog from "../../ui/ConfirmDialog.vue";
import Switch from "../../ui/Switch.vue";
import { useGitStore } from "../project/git-store";
import { useProjectStore } from "../project/project-store";
import { githubOf } from "./github-api";
import { usePublishStore } from "./publish-store";
import { useSyncStore } from "./sync-store";

/** The title and the text of a new pull request. They begin with the commits and the template. */
const { agent } = defineProps<{
  /** The id of the agent that can write them. */
  agent?: string;
}>();
const emit = defineEmits<{ close: [] }>();

const { folder } = useProjectStore();
const { head } = useGitStore();
const sync = useSyncStore();
const settings = useSettingsStore();
const publish = usePublishStore();

const wanted = reactive({ title: "", body: "", base: "", isDraft: false });
const isWriting = shallowRef(false);
const problem = shallowRef("");
const isPushing = computed(() => !sync.sync?.isPublished || sync.sync.ahead > 0);
const isMaking = computed(() => publish.work.doing !== null);

async function begin() {
  if (!folder) return;
  try {
    const draft = await githubOf(folder).draft();
    // The user can already have begun.
    for (const key of ["title", "body", "base"] as const) wanted[key] ||= draft[key];
  } catch (reason) {
    problem.value = publish.textOf(reason);
  }
}
void begin();

async function write() {
  if (!folder || !agent || isWriting.value) return;
  isWriting.value = true;
  problem.value = "";
  try {
    Object.assign(wanted, await githubOf(folder).write(agent, wanted.base, settings.creditsKraken));
  } catch (reason) {
    problem.value = `Could not write the text. ${publish.textOf(reason)}`;
  } finally {
    isWriting.value = false;
  }
}

async function create() {
  if (isMaking.value) return;
  problem.value = wanted.title.trim() ? "" : "Write a title first.";
  if (problem.value) return;
  if (await publish.createPullRequest({ ...wanted })) emit("close");
  else problem.value = publish.work.problem;
}
</script>

<template>
  <ConfirmDialog
    title="Create a pull request"
    :confirm-label="isMaking ? (publish.work.doing ?? '') : isPushing ? 'Push and create' : 'Create'"
    @confirm="create"
    @cancel="emit('close')"
  >
    <div class="form">
      <label class="base">
        <span>Merge “{{ head?.branch }}” into</span>
        <input v-model.trim="wanted.base" class="field" type="text" autocomplete="off" spellcheck="false" />
      </label>
      <input v-model="wanted.title" class="field" type="text" placeholder="Title" aria-label="Title" />
      <textarea
        v-model="wanted.body"
        class="field body"
        placeholder="What changes, and why?"
        aria-label="Description"
        rows="7"
      />
      <div class="row">
        <button v-if="agent" type="button" class="write" :disabled="isWriting || !wanted.base" @click="write">
          <PenSparkle :size="14" aria-hidden="true" />
          {{ isWriting ? "Writing…" : "Write it for me" }}
        </button>
        <label class="draft">
          Draft
          <Switch v-model="wanted.isDraft" />
        </label>
      </div>
      <p v-if="problem" class="problem" role="alert">{{ problem }}</p>
    </div>
  </ConfirmDialog>
</template>

<style scoped src="./dialog-form.css"></style>
<style scoped>
.base {
  display: flex;
  align-items: center;
  gap: var(--space-2);
}

.base > span {
  flex: none;
  max-width: 60%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.body {
  height: auto;
  max-height: 40vh;
  padding-block: var(--space-2);
  line-height: 1.45;
  resize: none;
  field-sizing: content;
}

.write {
  display: flex;
  align-items: center;
  gap: 6px;
  height: 28px;
  padding: 0;
  border: 0;
  background: none;
  color: var(--text-secondary);
  font: inherit;
  transition: color var(--duration-fast) var(--ease-out);
}

.write:hover {
  color: var(--text-primary);
}

.write:disabled {
  color: var(--text-tertiary);
  pointer-events: none;
}

.draft {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  margin-left: auto;
}
</style>
