<script setup lang="ts">
import { storeToRefs } from "pinia";
import { computed } from "vue";
import { shortcutLabel } from "../../lib/platform";
import SessionList from "../../ui/SessionList.vue";
import { titleOf, useWebStore } from "./web-store";

/** The user wants to see a page, and not only the list. */
const emit = defineEmits<{ open: [] }>();

const store = useWebStore();
const { pages, active, profiles } = storeToRefs(store);
const items = computed(() =>
  pages.value.map((page) => ({
    id: page.id,
    title: titleOf(page),
    // Only one that is not the usual one is worth the room.
    detail: page.profile === null ? undefined : profiles.value.find(({ id }) => id === page.profile)?.name,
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
    @create="(store.create(), emit('open'))"
    @select="(store.activate($event), emit('open'))"
    @remove="store.close"
  />
</template>
