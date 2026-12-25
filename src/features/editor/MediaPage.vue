<script setup lang="ts">
import { computed, shallowRef, watch } from "vue";
import { isMac } from "../../lib/platform";
import Button from "../../ui/Button.vue";
import { filesOf, projectApi } from "../project/api";
import { baseName } from "../project/project-store";
import { mediaKind } from "./media-kind";
import type { OpenFile } from "./open-files-store";

const { file } = defineProps<{ file: OpenFile }>();

const kind = computed(() => mediaKind(file.path) ?? "picture");
const name = computed(() => baseName(file.path));
/** Such as "2.4 MB". */
function fileSize(bytes: number): string {
  const [unit, name] = bytes < 1e6 ? [1e3, "KB"] : bytes < 1e9 ? [1e6, "MB"] : [1e9, "GB"];
  const count = bytes / unit;
  return `${count < 10 ? count.toFixed(1) : Math.round(count)} ${name}`;
}
/** Another version is another address, so that the new one shows. */
const source = computed(() => filesOf(file.project).mediaAddress(file.path, file.version ?? ""));

const pixels = shallowRef("");
const isBroken = shallowRef(false);
/** At its real size. Else it is as large as fits. */
const isFull = shallowRef(false);
/** False when all of it shows already. */
const canGrow = shallowRef(false);
watch(source, () => {
  pixels.value = "";
  isBroken.value = false;
});

const facts = computed(() => [pixels.value, file.size !== undefined && fileSize(file.size)].filter(Boolean).join(", "));

function measurePicture({ target }: Event) {
  const { naturalWidth, naturalHeight, clientWidth, clientHeight } = target as HTMLImageElement;
  if (naturalWidth > 0) pixels.value = `${naturalWidth} × ${naturalHeight}`;
  canGrow.value = isFull.value || naturalWidth > clientWidth + 1 || naturalHeight > clientHeight + 1;
}

function measureFilm({ target }: Event) {
  const { videoWidth, videoHeight } = target as HTMLVideoElement;
  if (videoWidth > 0) pixels.value = `${videoWidth} × ${videoHeight}`;
}
</script>

<template>
  <section class="media" :class="{ full: isFull && kind === 'picture' }" :aria-label="name">
    <div v-if="isBroken" class="broken" role="alert">
      <p>“{{ name }}” is damaged, or its format cannot be shown here.</p>
      <Button @click="projectApi.reveal(`${file.project}/${file.path}`)">{{
        isMac ? "Show in Finder" : "Show in the file manager"
      }}</Button>
    </div>
    <template v-else>
      <button
        v-if="kind === 'picture'"
        type="button"
        class="frame"
        :disabled="!canGrow"
        :aria-label="isFull ? 'Fit into the window' : 'Show at full size'"
        @click="isFull = !isFull"
      >
        <img
          :key="source"
          class="picture"
          :src="source"
          :alt="name"
          draggable="false"
          @load="measurePicture"
          @error="isBroken = true"
        />
      </button>
      <video
        v-else-if="kind === 'film'"
        :key="source"
        class="film"
        :src="source"
        controls
        playsinline
        preload="metadata"
        @loadedmetadata="measureFilm"
        @error="isBroken = true"
      />
      <audio v-else :key="source" class="sound" :src="source" controls preload="metadata" @error="isBroken = true" />
      <p class="facts">{{ facts }}</p>
    </template>
  </section>
</template>

<style scoped>
.media {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: var(--space-3);
  min-height: 0;
  /* Clear of the tabs and the bottom bar, which float over the page. */
  padding: var(--space-6) var(--space-6) calc(var(--bottom-bar-clearance) + var(--editor-tabs-height) + var(--space-2));
}

.full {
  overflow: auto;
}

.frame {
  display: flex;
  flex: 0 1 auto;
  align-items: center;
  justify-content: center;
  max-width: 100%;
  max-height: 100%;
  min-height: 0;
  padding: 0;
  border: 0;
  border-radius: var(--radius-medium);
  background: none;
  cursor: zoom-in;
}

.frame:disabled {
  cursor: default;
}

.frame:focus-visible {
  outline: 2px solid var(--focus-ring);
  outline-offset: 2px;
}

.picture,
.film {
  width: auto;
  height: auto;
  min-width: 0;
  max-width: 100%;
  min-height: 0;
  max-height: 100%;
  border-radius: var(--radius-medium);
  object-fit: contain;
}

.full .frame {
  flex: none;
  max-width: none;
  margin: auto;
  cursor: zoom-out;
}

.full .picture {
  max-width: none;
  max-height: none;
}

.film {
  flex: 0 1 auto;
}

.sound {
  width: min(100%, 480px);
}

.facts {
  flex: none;
  min-height: 1lh;
  margin: 0;
  color: var(--text-tertiary);
  font-size: 12px;
  font-variant-numeric: tabular-nums;
}

.broken {
  display: grid;
  justify-items: center;
  gap: var(--space-3);
  color: var(--text-secondary);
  font-size: var(--text-small);
}

.broken p {
  margin: 0;
}
</style>
