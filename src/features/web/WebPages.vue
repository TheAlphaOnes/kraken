<script setup lang="ts">
import { storeToRefs } from "pinia";
import { computed } from "vue";
import { shortcutLabel } from "../../lib/platform";
import { RecordCircle3, SidebarRight } from "reicon-vue";
import IconButton from "../../ui/IconButton.vue";
import SessionList from "../../ui/SessionList.vue";
import { useChatsStore } from "../chat/chats-store";
import { titleOf, useWebStore, type WebPage } from "./web-store";

const store = useWebStore();
const { pages, active, profiles } = storeToRefs(store);
const chats = useChatsStore();

/** The chat whose agent has the page, or its profile. The usual profile is not worth the room. */
function detailOf({ agent, profile }: WebPage): string | undefined {
  if (agent) return chats.chatOf(agent.chat)?.title || "New chat";
  return profile === null ? undefined : profiles.value.find(({ id }) => id === profile)?.name;
}
const items = computed(() =>
  pages.value.map((page) => ({
    id: page.id,
    title: titleOf(page),
    detail: detailOf(page),
  })),
);
</script>

<template>
  <SessionList
    title="Pages"
    create-label="New page"
    remove-label="Close"
    :shortcut="shortcutLabel('T')"
    :items="items"
    :active-id="active?.id ?? null"
    @create="store.create()"
    @select="store.activate($event)"
    @remove="store.close"
  >
    <template #icon="{ item }">
      <RecordCircle3 v-if="store.pageOf(item.id)?.agent" class="agent" :size="14" aria-label="Agent" />
    </template>
    <template #detail="{ item }">
      <span v-if="item.detail" class="owner">{{ item.detail }}</span>
    </template>
    <template #actions="{ item }">
      <IconButton small :icon="SidebarRight" label="Move to the sidebar" @click="store.setAside(item.id)" />
    </template>
  </SessionList>
</template>

<style scoped>
.agent {
  flex: none;
  color: var(--text-tertiary);
}

.owner {
  flex: 0 1 auto;
  max-width: 50%;
  margin-left: auto;
  overflow: hidden;
  color: var(--text-tertiary);
  font-size: var(--text-small);
  text-overflow: ellipsis;
  white-space: nowrap;
}
</style>
