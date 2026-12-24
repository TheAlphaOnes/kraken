<script setup lang="ts">
import { shallowRef } from "vue";
import Button from "../../ui/Button.vue";
import ChoiceGroup from "../../ui/ChoiceGroup.vue";
import { baseName, useProjectStore } from "../project/project-store";
import CommitStep from "./CommitStep.vue";

/** Makes a repository on GitHub from the one on this computer. */
const emit = defineEmits<{ publish: [name: string, isPrivate: boolean]; back: [] }>();

const name = shallowRef(baseName(useProjectStore().openPath ?? "").replace(/[^A-Za-z0-9._-]+/g, "-"));
const who = shallowRef<"private" | "public">("private");
const WHO = [
  { value: "private", label: "Private" },
  { value: "public", label: "Public" },
] as const;
const ABOUT = {
  private: "Only you and those you invite can see it.",
  public: "Everybody can see the code and all commits.",
};

const publish = () => name.value.trim() && emit("publish", name.value.trim(), who.value === "private");
</script>

<template>
  <CommitStep title="Publish on GitHub" @back="emit('back')">
    <label class="label">
      Name
      <input
        v-model="name"
        class="field"
        type="text"
        placeholder="name, or owner/name"
        autocomplete="off"
        spellcheck="false"
        @keydown.enter.prevent="publish"
      />
    </label>
    <ChoiceGroup v-model="who" class="who" :options="WHO" label="Who can see it" />
    <p class="about">{{ ABOUT[who] }}</p>
    <Button variant="primary" :disabled="!name.trim()" @click="publish">
      {{ who === "private" ? "Publish" : "Publish for everybody" }}
    </Button>
  </CommitStep>
</template>

<style scoped>
.who > :deep(*) {
  flex: 1;
  justify-content: center;
}
</style>
