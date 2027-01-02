<script setup lang="ts">
import { computed, onBeforeUnmount, shallowRef, watch } from "vue";
import { Play, StopCircle } from "reicon-vue";
import Button from "../../ui/Button.vue";
import ConfirmDialog from "../../ui/ConfirmDialog.vue";
import CopyButton from "../../ui/CopyButton.vue";
import IconButton from "../../ui/IconButton.vue";
import SessionList from "../../ui/SessionList.vue";
import { useTerminalsStore } from "../terminal/terminals-store";
import type { Device } from "./api";
import DeviceScreen from "./DeviceScreen.vue";
import { useDevicesStore } from "./devices-store";

/** The iOS simulators and Android emulators of the computer, in the right sidebar, with their live screens. */
const { isVisible } = defineProps<{ isVisible: boolean }>();
const emit = defineEmits<{ picture: [file: File] }>();

const store = useDevicesStore();
const terminals = useTerminalsStore();
/** The simulator that the Simulator space shows, if it shows one. */
const shown = computed(() => store.shown);
/** The one that the user wants to stop while an agent may still need it. */
const stopping = shallowRef<Device | null>(null);
let isHere = true;

const devices = computed(() => (store.found?.kind === "devices" ? store.found.devices : []));
const byId = computed(() => new Map(devices.value.map((device) => [device.id, device])));

function busyOf(id: string) {
  const what = store.busy.get(id);
  return what ? (what === "start" ? "Starting…" : "Stopping…") : null;
}

const problems = computed(() => (store.found?.kind === "devices" ? store.found.problems : []));
/** Rust lists iOS first. The headings only stand there when there are both. */
const hasBoth = computed(() => new Set(devices.value.map((device) => device.platform)).size > 1);

const items = computed(() =>
  devices.value.map((device) => ({
    id: device.id,
    title: device.name,
    group: hasBoth.value ? (device.platform === "ios" ? "iOS" : "Android") : undefined,
    detail:
      busyOf(device.id) ??
      [device.model !== device.name && device.model, device.system, device.isOn && "On"].filter(Boolean).join(" · "),
  })),
);

const failures = computed(() =>
  [...store.failures].map(([id, reason]) => ({ id, name: byId.value.get(id)?.name ?? "Simulator", reason })),
);

async function start(device: Device) {
  // The store keeps why it failed, also after the user left.
  const started = await store.boot(device.id).catch(() => null);
  if (started && isHere && isVisible && shown.value === null) store.show(started);
}

function stop(device: Device) {
  stopping.value = null;
  void store.stop(device.id).catch(() => {}); // As above.
}

function choose(device: Device) {
  if (store.busy.has(device.id)) return;
  if (device.isOn) store.show(device);
  else void start(device);
}

function select(id: string) {
  const device = byId.value.get(id);
  if (device) choose(device);
}

function act(device: Device) {
  if (!device.isOn) choose(device);
  else if (store.isInUse(device.id)) stopping.value = device;
  else stop(device);
}

function closeScreen() {
  store.hide();
  void store.look();
}

watch(
  () => isVisible,
  (visible) => visible && void store.look(),
  { immediate: true },
);
onBeforeUnmount(() => (isHere = false));
</script>

<template>
  <DeviceScreen
    v-if="shown"
    :key="shown.id"
    class="device"
    :device="shown"
    :is-visible="isVisible"
    @close="closeScreen"
    @picture="emit('picture', $event)"
  />
  <div v-else class="all">
    <SessionList
      v-if="store.found?.kind === 'devices'"
      class="items"
      title="Simulator"
      :items="items"
      :active-id="null"
      empty-text="No iOS simulators or Android emulators are set up. Add one in Xcode or Android Studio."
      @select="select"
    >
      <template #detail="{ item }">
        <span class="system" :class="{ on: byId.get(item.id)?.isOn && !busyOf(item.id) }">{{ item.detail }}</span>
      </template>
      <template #actions="{ item }">
        <IconButton
          v-if="!busyOf(item.id) && byId.get(item.id)"
          small
          :icon="byId.get(item.id)!.isOn ? StopCircle : Play"
          :label="byId.get(item.id)!.isOn ? `Stop ${item.title}` : `Start ${item.title}`"
          @click="act(byId.get(item.id)!)"
        />
      </template>
    </SessionList>

    <div v-else-if="store.found?.kind === 'noXcode'" class="note">
      <p>
        Install Xcode for iOS simulators, or Android Studio with its SDK and emulator for Android emulators. Set
        ANDROID_HOME when the SDK is not in its usual place.
      </p>
      <Button :disabled="store.isLoading" @click="store.look()">Check again</Button>
    </div>
    <div v-else-if="store.found?.kind === 'noNode'" class="note">
      <p>Node.js is needed to show the simulators.</p>
      <Button :disabled="store.isLoading" @click="store.look()">Check again</Button>
    </div>
    <div v-else-if="store.found?.kind === 'noHub'" class="note">
      <p>Install the device hub once to show the simulators.</p>
      <p class="command">
        <code>{{ store.found.command }}</code>
        <CopyButton :text="store.found.command" label="Copy the install command" />
      </p>
      <div class="buttons">
        <Button @click="terminals.request(store.found.command)">Install in a terminal</Button>
        <Button :disabled="store.isLoading" @click="store.look()">Check again</Button>
      </div>
    </div>
    <div v-else-if="store.isLoading" class="note">
      <p role="status">Looking for simulators…</p>
    </div>

    <div v-if="store.problem" class="note">
      <p class="failed" role="alert">The list of the simulators could not be loaded. {{ store.problem }}</p>
      <Button :disabled="store.isLoading" @click="store.look()">Try again</Button>
    </div>
    <p v-for="failure in failures" :key="failure.id" class="problem" role="alert">
      {{ failure.name }}: {{ failure.reason }}
    </p>
    <p v-for="reason in problems" :key="reason" class="problem" role="alert">{{ reason }}</p>

    <ConfirmDialog
      v-if="stopping"
      :title="`Stop ${stopping.name}?`"
      :confirm-label="stopping.platform === 'ios' ? 'Stop simulator' : 'Stop emulator'"
      is-danger
      @confirm="stop(stopping)"
      @cancel="stopping = null"
    >
      An agent of a chat that still works used it a moment ago, and loses it.
    </ConfirmDialog>
  </div>
</template>

<style scoped>
.all {
  display: flex;
  flex-direction: column;
  height: 100%;
}

.items {
  flex: 0 1 auto;
  min-height: 0;
}

.note {
  display: grid;
  justify-items: start;
  gap: var(--space-3);
  padding: var(--space-2) var(--space-3);
  color: var(--text-secondary);
  font-size: var(--text-small);
}

.note p {
  margin: 0;
}

.command {
  display: flex;
  align-items: flex-start;
  gap: var(--space-2);
  max-width: 100%;
}

.command code {
  flex: 1;
  min-width: 0;
  color: var(--text-primary);
  font: 12px var(--font-mono);
  overflow-wrap: anywhere;
  user-select: text;
}

.buttons {
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-2);
}

.system {
  flex: none;
  max-width: 45%;
  overflow: hidden;
  color: var(--text-tertiary);
  font-size: 12px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.system.on {
  color: var(--accent-text);
}

.failed {
  color: var(--text-danger);
}

.problem {
  white-space: pre-line;
  margin: 0;
  padding: var(--space-2) var(--space-4) 0;
  color: var(--text-danger);
  font-size: var(--text-small);
}
</style>
