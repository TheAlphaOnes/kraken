<script setup lang="ts">
import { storeToRefs } from "pinia";
import { computed } from "vue";
import { shortcutLabel } from "../../lib/platform";
import SessionList from "../../ui/SessionList.vue";
import { titleOf, useWebStore } from "./web-store";

const store = useWebStore();
const { pages, active } = storeToRefs(store);
const items = computed(() => pages.value.map((page) => ({ id: page.id, title: titleOf(page) })));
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
    @select="store.activate"
    @remove="store.close"
  />
</template>
