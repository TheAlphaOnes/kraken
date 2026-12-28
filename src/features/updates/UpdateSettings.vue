<script setup lang="ts">
import { storeToRefs } from "pinia";
import { computed, nextTick, useTemplateRef, watch } from "vue";
import { version } from "../../../package.json";
import { isMac } from "../../lib/platform";
import { useSettingsStore } from "../../lib/settings";
import Button from "../../ui/Button.vue";
import MarkdownText from "../../ui/markdown/MarkdownText.vue";
import SettingRow from "../../ui/SettingRow.vue";
import Switch from "../../ui/Switch.vue";
import { useUpdatesStore } from "./updates-store";

const updates = useUpdatesStore();
const { update, isLooking, lookedAt, problem, isWanted } = storeToRefs(updates);
const { looksForUpdates, skippedUpdate } = storeToRefs(useSettingsStore());

const title = computed(() => (update.value ? `KrakenCode ${update.value.version} is available` : `Version ${version}`));

const description = computed(() => {
  if (isLooking.value) return "Looking for a newer one…";
  if (!update.value) return lookedAt.value ? "This is the newest one." : "";
  const { installer } = update.value;
  if (!installer) return `You have ${version}. The installers are on its page.`;
  const how = isMac ? "Open the file and drag KrakenCode into Applications." : "Close KrakenCode, then open the file.";
  return `You have ${version}. ${Math.ceil(installer.size / 1_000_000)} MB. ${how}`;
});

/** A release also tells how to install it, which the user of the app knows. */
const whatIsNew = computed(() => {
  const [, ...parts] = (update.value?.notes ?? "").split(/^## /m);
  const part = parts.find((text) => /^(new|what)/i.test(text));
  return part?.slice(part.indexOf("\n") + 1).trim() ?? "";
});

const isSkipped = computed(() => update.value?.version === skippedUpdate.value);
const skip = () => (skippedUpdate.value = isSkipped.value ? "" : (update.value?.version ?? ""));

const root = useTemplateRef("root");
watch(
  isWanted,
  async (wanted) => {
    if (!wanted) return;
    isWanted.value = false;
    await nextTick();
    root.value?.scrollIntoView({ block: "start" });
    root.value?.focus({ preventScroll: true });
  },
  { immediate: true, flush: "post" },
);
</script>

<template>
  <div ref="root" class="updates" tabindex="-1">
    <SettingRow :title="title" :description="description" aria-live="polite">
      <div v-if="update" class="choices">
        <Button :title="isSkipped ? undefined : 'Hides it in the bottom bar until the next version'" @click="skip">
          {{ isSkipped ? "Remind me" : "Skip" }}
        </Button>
        <Button variant="primary" @click="updates.download">
          {{ update.installer ? "Download" : "Open its page" }}
        </Button>
      </div>
      <Button v-else :disabled="isLooking" @click="updates.look">Look for updates</Button>
    </SettingRow>
    <p v-if="problem" class="problem" role="alert">{{ problem }}</p>
    <details v-if="whatIsNew" class="new" open>
      <summary>What is new</summary>
      <MarkdownText class="notes" :source="whatIsNew" />
    </details>
    <SettingRow title="Look for updates by itself" description="Asks GitHub for the newest version a few times a day.">
      <Switch v-model="looksForUpdates" aria-label="Look for updates by itself" />
    </SettingRow>
  </div>
</template>

<style scoped>
.updates {
  outline: none;
  scroll-margin-top: var(--space-6);
}

.choices {
  display: flex;
  gap: var(--space-2);
}

.problem {
  margin: 0 0 var(--space-2);
  color: var(--text-danger);
  font-size: 12px;
}

.new {
  padding-bottom: var(--space-3);
  font-size: var(--text-small);
}

.new summary {
  width: fit-content;
  color: var(--text-tertiary);
  font-size: 12px;
  cursor: default;
}

.new summary:hover {
  color: var(--text-primary);
}

.notes {
  margin-top: var(--space-2);
  color: var(--text-secondary);
  font-size: var(--text-small);
}
</style>
