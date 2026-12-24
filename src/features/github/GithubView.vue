<script setup lang="ts">
import { shallowRef, watch } from "vue";
import ChoiceGroup from "../../ui/ChoiceGroup.vue";
import type { ItemKind } from "../git/github-api";
import { beginChat, problemText, workOf, type Work } from "./begin-chat";
import ItemList from "./ItemList.vue";
import ItemPage from "./ItemPage.vue";
import type { ProjectItem } from "./items-store";

/** The pull requests and the issues of all projects. Each one can become a chat. */
const emit = defineEmits<{ chat: [] }>();

const TABS = [
  { value: "pullRequest", label: "Pull requests" },
  { value: "issue", label: "Issues" },
] as const;
const TAB_KEY = "kraken.github-tab";
const kind = shallowRef<ItemKind>(localStorage.getItem(TAB_KEY) === "issue" ? "issue" : "pullRequest");
const shown = shallowRef<ProjectItem | null>(null);
watch(kind, (kind) => {
  localStorage.setItem(TAB_KEY, kind);
  shown.value = null;
  problem.value = "";
});

const opening = shallowRef<string | null>(null);
const problem = shallowRef("");
async function begin(item: ProjectItem, work: Work) {
  if (opening.value) return;
  opening.value = item.url;
  problem.value = "";
  try {
    await beginChat(item, work);
    emit("chat");
  } catch (reason) {
    problem.value = problemText(reason);
  } finally {
    opening.value = null;
  }
}

function show(item: ProjectItem | null) {
  shown.value = item;
  problem.value = "";
}
</script>

<template>
  <div class="github">
    <header class="header">
      <h1 class="heading">GitHub</h1>
      <ChoiceGroup v-model="kind" :options="TABS" label="Pull requests or issues" />
    </header>
    <ItemPage
      v-if="shown"
      :key="shown.url"
      class="tab"
      :item="shown"
      :is-opening="opening === shown.url"
      :problem="problem"
      @close="show(null)"
      @begin="begin(shown, $event)"
    />
    <!-- Kept, so that its search and place are still there after a look at one. -->
    <KeepAlive>
      <ItemList
        v-if="!shown"
        :key="kind"
        class="tab"
        :kind="kind"
        :opening="opening"
        :problem="problem"
        @show="show"
        @begin="begin($event, workOf($event))"
        @leave="emit('chat')"
      />
    </KeepAlive>
  </div>
</template>

<style scoped>
.github {
  display: flex;
  flex-direction: column;
  height: 100%;
}

.header {
  display: flex;
  flex: none;
  align-items: center;
  justify-content: space-between;
  width: 100%;
  max-width: calc(var(--composer-width) + 2 * var(--space-3));
  margin-inline: auto;
  padding: var(--space-6) var(--space-6) 0;
}

.heading {
  margin: 0;
  font-size: 20px;
  font-weight: 600;
  letter-spacing: -0.02em;
}

.tab {
  flex: 1;
  min-height: 0;
}
</style>
