import { defineStore, storeToRefs } from "pinia";
import { computed, shallowRef, watch } from "vue";
import { useSettingsStore } from "../../lib/settings";
import { updatesApi, type Update } from "./api";

/** The start of the app has more important work. */
const FIRST_LOOK = 5_000;
const LOOK_AGAIN = 6 * 60 * 60 * 1000;

export const useUpdatesStore = defineStore("updates", () => {
  const { looksForUpdates, skippedUpdate } = storeToRefs(useSettingsStore());

  const update = shallowRef<Update | null>(null);
  const isLooking = shallowRef(false);
  /** When it last got an answer. */
  const lookedAt = shallowRef<number | null>(null);
  const problem = shallowRef("");
  /** The user came for the update, so the settings scroll to it. */
  const isWanted = shallowRef(false);

  /** What the bottom bar tells about. The settings also show one that the user skipped. */
  const news = computed(() => (update.value?.version === skippedUpdate.value ? null : update.value));

  async function look(): Promise<void> {
    if (isLooking.value) return;
    isLooking.value = true;
    problem.value = "";
    try {
      update.value = await updatesApi.find();
      lookedAt.value = Date.now();
    } catch (reason) {
      // One that was found before is still there.
      problem.value = String(reason);
    } finally {
      isLooking.value = false;
    }
  }

  async function download(): Promise<void> {
    if (!update.value) return;
    problem.value = "";
    const { installer, page } = update.value;
    await updatesApi
      .open(installer?.address ?? page)
      .catch((reason) => (problem.value = `The browser did not open: ${reason}`));
  }

  /** Looks now and then, as long as the setting is on. Call it once. */
  function watchForUpdates(): void {
    watch(
      looksForUpdates,
      (isOn, _, onCleanup) => {
        if (!isOn) return;
        const first = window.setTimeout(look, FIRST_LOOK);
        const again = window.setInterval(look, LOOK_AGAIN);
        onCleanup(() => {
          window.clearTimeout(first);
          window.clearInterval(again);
        });
      },
      { immediate: true },
    );
  }

  return { update, news, isLooking, lookedAt, problem, isWanted, look, download, watchForUpdates };
});
