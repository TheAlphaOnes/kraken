<script setup lang="ts">
import { storeToRefs } from "pinia";
import { computed, shallowRef, watch } from "vue";
import { fileSize } from "../../lib/file-size";
import { CHAT_SPACE_AFTER, useSettingsStore } from "../../lib/settings";
import Button from "../../ui/Button.vue";
import ChoiceGroup from "../../ui/ChoiceGroup.vue";
import ConfirmDialog from "../../ui/ConfirmDialog.vue";
import SettingRow from "../../ui/SettingRow.vue";
import { useProjectStore } from "../project/project-store";
import BrailleLoader from "./BrailleLoader.vue";
import { MANUAL_DAYS, useChatSpaceStore } from "./chat-space-store";

const CHOICES = CHAT_SPACE_AFTER.map((value) => ({ value, label: value === "never" ? "Never" : `${value} days` }));

const settings = useSettingsStore();
const space = useChatSpaceStore();
const { size, freeable, isMeasuring, progress, outcome, problem } = storeToRefs(space);
const { places, openPath } = storeToRefs(useProjectStore());

const project = computed(() => places.value.find(({ path }) => path === openPath.value)?.name);
const days = computed(() => (settings.freesChatsAfter === "never" ? MANUAL_DAYS : settings.freesChatsAfter));
const asking = shallowRef(false);

watch(
  [openPath, () => settings.freesChatsAfter],
  () => {
    outcome.value = "";
    void space.measure();
  },
  { immediate: true },
);

const about = computed(() => {
  if (progress.value) return `Freeing up space: chat ${progress.value.done + 1} of ${progress.value.of}.`;
  if (isMeasuring.value) return "Measuring…";
  if (size.value === null) return problem.value;
  const free = freeable.value > 0 ? `${fileSize(freeable.value)} can be freed.` : "Nothing to free now.";
  return [outcome.value, `${fileSize(size.value)} on this computer.`, free, problem.value].filter(Boolean).join(" ");
});

function confirm() {
  asking.value = false;
  void space.freeUp();
}
</script>

<template>
  <div>
    <SettingRow
      title="Free up space from old chats"
      description="Removes what commands, reads and searches printed, and the thinking, from chats without activity. Messages, edits and attached files stay. It cannot be undone."
    >
      <ChoiceGroup v-model="settings.freesChatsAfter" :options="CHOICES" label="Free up space from old chats" />
    </SettingRow>
    <SettingRow v-if="project" :title="`Chats of ${project}`" :description="about">
      <BrailleLoader v-if="progress || isMeasuring" rhythm="work" />
      <!-- One button, so that it keeps the focus when its work begins. -->
      <Button :disabled="!progress && freeable === 0" @click="progress ? space.stop() : (asking = true)">
        {{ progress ? "Stop" : freeable > 0 ? `Free up ${fileSize(freeable)}…` : "Free up space…" }}
      </Button>
    </SettingRow>
    <ConfirmDialog
      v-if="asking"
      :title="`Free up ${fileSize(freeable)}?`"
      confirm-label="Free up space"
      is-danger
      @confirm="confirm"
      @cancel="asking = false"
    >
      In the chats of <strong>{{ project }}</strong> without activity for {{ days }} days, this removes what commands,
      reads and searches printed, and what the agents thought. Every message and step stays, with its command or file (a
      very long command is cut), and so do edits, plans, questions and attached files. It cannot be undone.
    </ConfirmDialog>
  </div>
</template>
