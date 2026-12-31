import { defineStore } from "pinia";
import { shallowRef } from "vue";
import { deviceApi, type Found } from "./api";

/** The iOS simulators of this computer, and what is missing before there can be any. */
export const useDevicesStore = defineStore("devices", () => {
  const found = shallowRef<Found | null>(null);
  const isLoading = shallowRef(false);
  const problem = shallowRef<string | null>(null);
  let asking: Promise<void> | null = null;

  function look(): Promise<void> {
    if (asking) return asking;
    isLoading.value = true;
    problem.value = null;
    asking = (async () => {
      try {
        found.value = await deviceApi.look();
      } catch (reason) {
        problem.value = String(reason);
      } finally {
        isLoading.value = false;
        asking = null;
      }
    })();
    return asking;
  }

  return { found, isLoading, problem, look };
});
