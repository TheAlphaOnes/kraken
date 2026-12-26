<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, shallowRef, useTemplateRef, watch } from "vue";
import { useSettingsStore } from "../../lib/settings";
import { isMotionOff } from "../../ui/motion";

/**
 * Neko, on the edge of the message box. What it does tells how the chat stands: it strolls while the agent works,
 * looks up when the agent needs the user, washes when the reply is done, and then sleeps.
 * It takes only room that is free in its line, so it never covers anything.
 */
const { mood } = defineProps<{ mood: "works" | "asks" | "rests" }>();

/** A drawing is this wide and high, in CSS pixels. */
const SIZE = 32;
/** With less room it stays away. */
const LEAST_ROOM = 2 * SIZE;
const STEP = 8;

/** The column and the row of each drawing in the picture. */
const POSES = {
  sit: [[3, 3]],
  alert: [[7, 3]],
  yawn: [[3, 2]],
  sleep: [
    [2, 0],
    [2, 1],
  ],
  wash: [
    [5, 0],
    [6, 0],
    [7, 0],
  ],
  left: [
    [4, 2],
    [4, 3],
  ],
  right: [
    [3, 0],
    [3, 1],
  ],
  scratchLeft: [
    [4, 0],
    [4, 1],
  ],
  scratchRight: [
    [2, 2],
    [2, 3],
  ],
} as const;
type Pose = keyof typeof POSES;

const settings = useSettingsStore();
const strip = useTemplateRef<HTMLElement>("strip");
const room = shallowRef(0);
const x = shallowRef(place.x);
const pose = shallowRef<Pose>("sleep");
const frame = shallowRef(0);
const isThere = computed(() => room.value >= LEAST_ROOM);
const farthest = () => Math.max(0, room.value - SIZE);

const look = computed(() => {
  const drawings = POSES[pose.value];
  const [column, row] = drawings[frame.value % drawings.length];
  return {
    transform: `translateX(${x.value}px)`,
    backgroundPosition: `${-column * SIZE}px ${-row * SIZE}px`,
  };
});

/** What it does, one drawing after the other. Each step says how long it stays, in milliseconds. */
type Act = Generator<number, void>;

const between = (least: number, most: number) => least + Math.random() * (most - least);

function* hold(next: Pose, time: number): Act {
  [pose.value, frame.value] = [next, 0];
  yield time;
}

function* repeat(next: Pose, times: number, time: number): Act {
  pose.value = next;
  for (frame.value = 0; frame.value < times; frame.value++) yield time;
}

/** The goal can move, such as the pointer. */
function* walkTo(goal: () => number): Act {
  for (let i = 0; ; i++) {
    const way = Math.min(farthest(), Math.max(0, goal())) - x.value;
    if (Math.abs(way) < STEP) return;
    x.value += Math.sign(way) * STEP;
    [pose.value, frame.value] = [way < 0 ? "left" : "right", i];
    yield 110;
  }
}

function* stroll(): Act {
  yield* hold("alert", 500);
  while (true) {
    const goal = Math.random() * farthest();
    yield* walkTo(() => goal);
    if (x.value < STEP) yield* repeat("scratchLeft", 8, 180);
    else if (x.value > farthest() - STEP) yield* repeat("scratchRight", 8, 180);
    else if (Math.random() < 0.3) yield* repeat("wash", 9, 220);
    yield* hold("sit", between(4000, 10_000));
  }
}

function* ask(): Act {
  while (true) {
    yield* hold("alert", 1600);
    yield* hold("sit", 5000);
  }
}

function* sleep(): Act {
  while (true) yield* repeat("sleep", 2, 1100);
}

function* rest(): Act {
  yield* hold("alert", 700);
  yield* repeat("wash", 12, 220);
  yield* hold("sit", 12_000);
  yield* hold("yawn", 1400);
  yield* sleep();
}

/** Of the pointer in the strip. Null when it is somewhere else. */
let pointer: number | null = null;
let isFollowing = false;
function* follow(): Act {
  yield* hold("alert", 350);
  while (pointer !== null) {
    yield* walkTo(() => (pointer ?? x.value + SIZE / 2) - SIZE / 2);
    yield* hold("sit", 250);
  }
  yield* hold("sit", 1500);
  isFollowing = false;
  begin(moodAct());
}

const moodAct = () => (mood === "works" ? stroll() : mood === "asks" ? ask() : rest());

let timer: ReturnType<typeof setTimeout> | undefined;
/** Without an act it only takes the pose of its mood, and nothing moves. */
function begin(act: Act | null): void {
  clearTimeout(timer);
  if (!act) {
    [pose.value, frame.value] = [mood === "works" ? "sit" : mood === "asks" ? "alert" : "sleep", 0];
    return;
  }
  const step = () => {
    // Nobody sees it, so it waits.
    if (document.hidden) return void (timer = setTimeout(step, 1000));
    const { value, done } = act.next();
    // An act that ends has begun another one.
    if (!done) timer = setTimeout(step, value);
  };
  step();
}

function handlePointer(event: PointerEvent) {
  if (isMotionOff() || !strip.value) return;
  pointer = event.clientX - strip.value.getBoundingClientRect().left;
  if (isFollowing) return;
  isFollowing = true;
  begin(follow());
}

function* enjoy(): Act {
  yield* repeat("wash", 9, 180);
  isFollowing = false;
  begin(pointer === null ? moodAct() : follow());
}
function pet() {
  if (isMotionOff()) return;
  // The pointer is on it, and must not end this.
  isFollowing = true;
  begin(enjoy());
}

watch([() => mood, () => settings.animations], () => {
  isFollowing = false;
  if (isThere.value) begin(isMotionOff() ? null : moodAct());
});
watch(isThere, (isThere) => {
  isFollowing = false;
  if (!isThere) clearTimeout(timer);
  // In a chat where nothing happens it sleeps already.
  else begin(isMotionOff() ? null : mood === "rests" ? sleep() : moodAct());
});

const observer = new ResizeObserver(([entry]) => {
  room.value = entry.contentRect.width;
  if (isThere.value) x.value = Math.min(x.value, farthest());
});
onMounted(() => {
  if (!strip.value) return;
  room.value = strip.value.clientWidth;
  x.value = Math.min(x.value, farthest());
  observer.observe(strip.value);
});
onBeforeUnmount(() => {
  observer.disconnect();
  clearTimeout(timer);
  place.x = x.value;
});
</script>

<script lang="ts">
/** It stays where it is when the user goes to another chat. */
const place = { x: Number.POSITIVE_INFINITY };
</script>

<template>
  <div ref="strip" class="strip" @pointermove="handlePointer" @pointerleave="pointer = null">
    <!-- Not a stop for the keyboard, and it leaves the focus in the message box. -->
    <button
      v-if="isThere"
      type="button"
      class="cat"
      tabindex="-1"
      aria-label="Pet the cat"
      :style="look"
      @mousedown.prevent
      @click="pet"
    />
  </div>
</template>

<style scoped>
.strip {
  position: relative;
  flex: 1 1 0;
  min-width: 0;
  /* As high as the line, so that the cat fits also when nothing else is in it. */
  height: 28px;
}

.cat {
  position: absolute;
  /* Its feet stand on the message box, which begins below the space of the line. */
  bottom: calc(-1 * var(--space-1) - 2px);
  left: 0;
  width: 32px;
  height: 32px;
  padding: 0;
  border: 0;
  outline: none;
  background: url("../../assets/neko/neko.gif") no-repeat;
  image-rendering: pixelated;
  transition: transform 110ms linear;
}
</style>
