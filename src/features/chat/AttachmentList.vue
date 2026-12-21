<script setup lang="ts">
import { shallowRef } from "vue";
import { FileText, X } from "reicon-vue";
import IconButton from "../../ui/IconButton.vue";
import ImageViewer from "../../ui/ImageViewer.vue";
import type { Attachment } from "./conversation";

const { attachments, removable = false } = defineProps<{
  attachments: Attachment[];
  removable?: boolean;
}>();

const emit = defineEmits<{ remove: [id: string] }>();

/** The picture that is shown large. */
const enlarged = shallowRef<{ name: string; source: string } | null>(null);
</script>

<template>
  <ul class="attachments" aria-label="Attachments">
    <li
      v-for="item in attachments"
      :key="item.id"
      :class="item.previewUrl ? 'picture' : 'file'"
      :title="item.path ?? item.name"
    >
      <template v-if="item.previewUrl">
        <button
          type="button"
          class="enlarge"
          :aria-label="`Show ${item.name} large`"
          @click="enlarged = { name: item.name, source: item.previewUrl }"
        >
          <img class="thumbnail" :src="item.previewUrl" alt="" draggable="false" />
        </button>
        <button
          v-if="removable"
          type="button"
          class="remove"
          :aria-label="`Remove ${item.name}`"
          @click="emit('remove', item.id)"
        >
          <X :size="12" aria-hidden="true" />
        </button>
      </template>
      <template v-else>
        <FileText class="icon" :size="16" aria-hidden="true" />
        <span class="name">{{ item.name }}</span>
        <IconButton v-if="removable" :icon="X" :label="`Remove ${item.name}`" @click="emit('remove', item.id)" />
      </template>
    </li>
    <!-- Shown at the end of the page. Here, so that the list stays the only root. -->
    <ImageViewer v-if="enlarged" v-bind="enlarged" @close="enlarged = null" />
  </ul>
</template>

<style scoped>
.attachments {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2);
  margin: 0;
  padding: 0;
  list-style: none;
}

.picture {
  position: relative;
}

.enlarge {
  display: block;
  width: 56px;
  height: 56px;
  padding: 0;
  border: 1px solid var(--border-default);
  border-radius: var(--radius-medium);
  background: var(--bg-hover);
  overflow: hidden;
  transition: border-color var(--duration-fast) var(--ease-out);
}

.enlarge:hover {
  border-color: var(--border-strong);
}

.thumbnail {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.remove {
  position: absolute;
  top: -6px;
  right: -6px;
  display: grid;
  place-items: center;
  width: 20px;
  height: 20px;
  padding: 0;
  border: 1px solid var(--border-default);
  border-radius: 50%;
  background: var(--bg-raised);
  color: var(--text-secondary);
  opacity: 0;
  transition: opacity var(--duration-fast) var(--ease-out);
}

/* Easier to hit than it looks. */
.remove::after {
  content: "";
  position: absolute;
  inset: -6px;
}

.picture:hover > .remove,
.remove:focus-visible {
  opacity: 1;
}

.remove:hover {
  color: var(--text-primary);
}

.file {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  max-width: 220px;
  min-height: 36px;
  padding-inline: var(--space-2) var(--space-1);
  border: 1px solid var(--border-default);
  border-radius: var(--radius-medium);
  background: var(--bg-hover);
  font-size: var(--text-small);
}

.icon {
  flex: none;
  color: var(--text-secondary);
}

.name {
  padding-right: var(--space-1);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
</style>
