<script setup lang="ts">
import { storeToRefs } from "pinia";
import { computed, onBeforeUnmount, shallowRef, watch } from "vue";
import { useSettingsStore, type CatPlace } from "../../lib/settings";
import { isMotionOff } from "../../ui/motion";
import { usePetStore } from "./pet-store";

/**
 * Neko. It stands only on the places made for it (`CatPerch.vue`), in room that is free, so it never covers anything.
 * What it does tells how the chat stands: it strolls while the agent works, looks up when the agent needs the user,
 * washes when the reply is done, and then sleeps. The user can carry it to another place, which is its home then.
 */
const { mood, chat, view } = defineProps<{
  mood: "works" | "asks" | "rests";
  /** The id of the chat that the mood is of. */
  chat: string | undefined;
  /** The view in the center. It changes as soon as the one before begins to leave. */
  view: string;
}>();

/** The places that leave with their view. */
const VIEW_OF: Partial<Record<CatPlace, string>> = { message: "agent", title: "agent", tabs: "editor" };
/** A drawing is this wide and high, in CSS pixels. */
const SIZE = 32;
/** With less room it stays away. */
const LEAST_ROOM = 40;
const STEP = 8;
/** Distance in pixels per walk frame while running between places. */
const RUN_STEP = 20;
/** How fast it walks from one place to another, in pixels per second. */
const PACE = 240;
/** Angle margin in radians before switching direction, so a moving target does not flicker the pose. */
const HYSTERESIS = (6 * Math.PI) / 180;
const SECTOR = Math.PI / 4;
/** How far the pointer moves before a press carries the cat, and is not a stroke. */
const GRIP = 4;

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
  /** From behind, on its way up. */
  up: [
    [1, 2],
    [1, 3],
  ],
  upright: [
    [0, 2],
    [0, 3],
  ],
  upleft: [
    [1, 0],
    [1, 1],
  ],
  down: [
    [6, 3],
    [7, 2],
  ],
  downright: [
    [5, 1],
    [5, 2],
  ],
  downleft: [
    [5, 3],
    [6, 1],
  ],
  /** Its legs hang down. */
  hang: [
    [6, 3],
    [7, 2],
  ],
} as const;
type Pose = keyof typeof POSES;

/** Clockwise from right (0 radians), matching `Math.atan2(dy, dx)`. */
const DIRECTIONS: readonly Pose[] = ["right", "downright", "down", "downleft", "left", "upleft", "up", "upright"];

const settings = useSettingsStore();
const { catPlace: home } = storeToRefs(settings);
const store = usePetStore();
const { perches, last } = store;

/** Where it stands. Null before it has found a place. */
const on = shallowRef<CatPlace | null>(null);
/** From the left end of its place. */
const x = shallowRef(0);
/** In the window, while it falls, walks to another place or is carried. */
const air = shallowRef<{ x: number; y: number } | null>(null);
const pose = shallowRef<Pose>("sleep");
const frame = shallowRef(0);
/** Where it was in each place, to go back there. */
const spots = new Map<CatPlace, number>();

const perch = computed(() => (on.value ? perches.get(on.value) : undefined));
const available = computed(() =>
  [...perches]
    .filter(([place, { room }]) => room >= LEAST_ROOM && (VIEW_OF[place] ?? view) === view)
    .map(([place]) => place),
);
const farthest = (place = on.value) => Math.max(0, ((place && perches.get(place)?.room) ?? 0) - SIZE);

const look = computed(() => {
  const drawings = POSES[pose.value];
  const [column, row] = drawings[frame.value % drawings.length];
  const at = air.value ? `translate(${air.value.x}px, ${air.value.y}px)` : `translateX(${x.value}px)`;
  return {
    transform: at,
    backgroundPosition: `${-column * SIZE}px ${-row * SIZE}px`,
    "--drop": `${perch.value?.drop ?? 0}px`,
  };
});

/** What it does, one drawing after the other. Each step says how long it stays, in milliseconds. 0 is one frame. */
type Act = Generator<number, void>;

const between = (least: number, most: number) => least + Math.random() * (most - least);
const within = (value: number, most: number) => Math.min(most, Math.max(0, value));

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
    const way = within(goal(), farthest()) - x.value;
    if (Math.abs(way) < STEP) return;
    x.value += Math.sign(way) * STEP;
    [pose.value, frame.value] = [way < 0 ? "left" : "right", i];
    yield 110;
  }
}

/** The left upper corner of the cat in the window, when it stands there. */
function cornerAt(place: CatPlace, x: number): { x: number; y: number } | null {
  const found = perches.get(place);
  const rect = found?.element.getBoundingClientRect() ?? last.get(place);
  return rect ? { x: rect.left + x, y: rect.bottom + (found?.drop ?? 0) - SIZE } : null;
}

const whereNow = () => air.value ?? (on.value && cornerAt(on.value, x.value));

/** The first place straight below. Without one, the nearest. */
function placeFor({ x, y }: { x: number; y: number }): CatPlace | null {
  let best: { place: CatPlace; distance: number } | null = null;
  for (const place of available.value) {
    const left = cornerAt(place, 0);
    if (!left) continue;
    const aside = Math.max(left.x - x, x - (left.x + farthest(place)), 0);
    const down = left.y - y;
    const isBelow = aside === 0 && down > -SIZE;
    // A way on its feet counts more than a fall, and a way up counts most.
    const distance = isBelow ? down : window.innerHeight + aside + (down < 0 ? -3 * down : down / 2);
    if (!best || distance < best.distance) best = { place, distance };
  }
  return best?.place ?? null;
}

function land(place: CatPlace, at: number): void {
  if (on.value) spots.set(on.value, x.value);
  [on.value, x.value, air.value] = [place, within(at, farthest(place)), null];
}

/** Where it falls, walks or climbs to now. */
let heading: CatPlace | null = null;

/** Moves it through the window, in one line. `ease` gets how much of the time is over, from 0 to 1. */
function* glideTo(end: () => { x: number; y: number }, time: number, ease = (part: number) => part): Act {
  const from = whereNow();
  if (!from) return;
  const start = performance.now();
  for (let part = 0; part < 1; part = (performance.now() - start) / time) {
    // The end can move meanwhile, such as in a sidebar that opens.
    const { x, y } = end();
    air.value = { x: from.x + (x - from.x) * ease(part), y: from.y + (y - from.y) * ease(part) };
    frame.value = Math.floor((performance.now() - start) / 110);
    yield 0;
  }
  air.value = end();
}

function* fallTo(floor: () => number): Act {
  const from = whereNow();
  if (!from || floor() - from.y < 1) return;
  pose.value = "hang";
  const time = Math.max(140, Math.sqrt((2 * (floor() - from.y)) / 0.0026));
  yield* glideTo(
    () => ({ x: from.x, y: floor() }),
    time,
    (part) => part * part,
  );
  yield* hold("yawn", 160);
}

function directionFor(dx: number, dy: number, current: number | null): number {
  const angle = Math.atan2(dy, dx);
  if (current !== null) {
    const delta = Math.atan2(Math.sin(angle - current * SECTOR), Math.cos(angle - current * SECTOR));
    if (Math.abs(delta) <= SECTOR / 2 + HYSTERESIS) return current;
  }
  return ((Math.round(angle / SECTOR) % 8) + 8) % 8;
}

/** Runs along the straight line to `end` at `PACE`, updating the angle as a moving target shifts. */
function* runTo(end: () => { x: number; y: number }): Act {
  const start = whereNow();
  if (!start) return;
  let { x, y } = start;
  let direction: number | null = null;
  let traveled = 0;
  let last = performance.now();
  while (true) {
    const now = performance.now();
    // Clamped so a hidden tab or frame pause does not jump the cat across the window.
    const dt = Math.min(0.05, Math.max(0, (now - last) / 1000));
    last = now;
    const target = end();
    const dx = target.x - x;
    const dy = target.y - y;
    const remaining = Math.hypot(dx, dy);
    if (remaining < 1) break;
    // Avoids a one-frame sideways twitch from subpixel rounding right as it lands.
    if (remaining >= 4 || direction === null) direction = directionFor(dx, dy, direction);
    pose.value = DIRECTIONS[direction];
    const step = PACE * dt;
    if (remaining <= step) {
      air.value = target;
      return;
    }
    x += (dx / remaining) * step;
    y += (dy / remaining) * step;
    traveled += step;
    air.value = { x, y };
    frame.value = Math.floor(traveled / RUN_STEP);
    yield 0;
  }
  if (air.value) air.value = end();
}

/** Straight down first after a drop, then along the straight line to `place`. `spot` is where it stops there. */
function* travelTo(place: CatPlace, spot?: number, afterDrop = false): Act {
  const from = whereNow();
  const left = cornerAt(place, 0);
  if (!from || !left) return;
  heading = place;
  const goal = within(spot ?? from.x - left.x, farthest(place));
  const corner = () => cornerAt(place, goal) ?? { x: left.x + goal, y: left.y };
  if (afterDrop) {
    if (left.y >= from.y) yield* fallTo(() => corner().y);
    // Below all places there is only the edge of the window.
    else yield* fallTo(() => window.innerHeight - SIZE);
  }
  yield* runTo(corner);
  land(place, goal);
  heading = null;
  yield* hold("sit", 300);
}

/** A free place other than the one it stands on now. */
function otherPlace(): CatPlace | undefined {
  const others = available.value.filter((place) => place !== on.value);
  return others[Math.floor(Math.random() * others.length)];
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
    // Now and then it looks at another free place and stays there a while.
    const next = Math.random() < 0.4 ? otherPlace() : undefined;
    if (next) yield* travelTo(next);
  }
}

function* ask(): Act {
  yield* hold("alert", 1000);
  while (true) {
    yield* hold("alert", 1600);
    yield* hold("sit", 5000);
  }
}

/** Sleeps where it is, and now and then wakes to take another free place. */
function* nap(): Act {
  while (true) {
    for (let i = Math.round(between(14, 28)); i > 0; i--) yield* repeat("sleep", 2, 1100);
    yield* hold("alert", 700);
    const next = otherPlace();
    if (next && Math.random() < 0.7) yield* travelTo(next);
    else yield* hold("sit", 1000);
  }
}

function* rest(): Act {
  yield* hold("alert", 700);
  yield* repeat("wash", 12, 220);
  yield* hold("sit", 12_000);
  yield* hold("yawn", 1400);
  yield* nap();
}

const moodAct = () => (mood === "works" ? stroll() : mood === "asks" ? ask() : rest());
/** In a chat where nothing happens it sleeps already. */
const quietAct = () => (mood === "rests" ? nap() : moodAct());

function* inOrder(...acts: (() => Act)[]): Act {
  for (const act of acts) yield* act();
}

let timer: ReturnType<typeof setTimeout> | undefined;
let nextFrame = 0;
function stop(): void {
  clearTimeout(timer);
  cancelAnimationFrame(nextFrame);
}

function begin(act: Act): void {
  stop();
  isFollowing = false;
  heading = null;
  const step = () => {
    // Nobody sees it, so it waits.
    if (document.hidden) return void (timer = setTimeout(step, 1000));
    const { value, done } = act.next();
    // An act that ends has begun another one.
    if (done) return;
    if (value === 0) nextFrame = requestAnimationFrame(step);
    else timer = setTimeout(step, value);
  };
  step();
}

/** Without movement it only takes the pose of its mood. */
function standStill(): void {
  stop();
  isFollowing = false;
  [pose.value, frame.value] = [mood === "works" ? "sit" : mood === "asks" ? "alert" : "sleep", 0];
}

/** Of the pointer over its place. Null when it is somewhere else. */
let pointer: number | null = null;
let isFollowing = false;
function* follow(): Act {
  yield* hold("alert", 350);
  while (pointer !== null) {
    yield* walkTo(() => (pointer ?? x.value + SIZE / 2) - SIZE / 2);
    yield* hold("sit", 250);
  }
  yield* hold("sit", 1500);
  begin(moodAct());
}

function handlePointer(event: PointerEvent) {
  if (isMotionOff() || air.value || !perch.value) return;
  pointer = event.clientX - perch.value.element.getBoundingClientRect().left;
  if (isFollowing) return;
  begin(follow());
  isFollowing = true;
}
const forgetPointer = () => (pointer = null);
watch(
  () => perch.value?.element,
  (element, before) => {
    before?.removeEventListener("pointermove", handlePointer);
    before?.removeEventListener("pointerleave", forgetPointer);
    pointer = null;
    element?.addEventListener("pointermove", handlePointer);
    element?.addEventListener("pointerleave", forgetPointer);
  },
);

function* enjoy(): Act {
  yield* repeat("wash", 9, 180);
  begin(pointer === null ? moodAct() : follow());
}
function stroke() {
  if (isMotionOff()) return;
  begin(enjoy());
  // The pointer is on it, and must not end this.
  isFollowing = true;
}

function* dangle(): Act {
  while (true) yield* repeat("hang", 2, 260);
}

/** Ends what a press began. Null when nothing is pressed. */
let letGo: (() => void) | null = null;
function handlePress(event: PointerEvent) {
  if (event.button !== 0 || letGo) return;
  const start = { x: event.clientX, y: event.clientY };
  const move = (event: PointerEvent) => {
    if (!store.isCarried && Math.hypot(event.clientX - start.x, event.clientY - start.y) < GRIP) return;
    // By the scruff of its neck.
    air.value = {
      x: within(event.clientX - SIZE / 2, window.innerWidth - SIZE),
      y: within(event.clientY - 6, window.innerHeight - SIZE),
    };
    store.target = placeFor(air.value);
    if (store.isCarried) return;
    store.isCarried = true;
    if (isMotionOff()) [pose.value, frame.value] = ["hang", 0];
    else begin(dangle());
  };
  const end = () => {
    letGo?.();
    if (!air.value) return stroke();
    const place = placeFor(air.value) ?? on.value;
    if (!place) return;
    home.value = place;
    if (isMotionOff()) {
      land(place, air.value.x - (cornerAt(place, 0)?.x ?? 0));
      standStill();
    } else begin(inOrder(() => travelTo(place, undefined, true), moodAct));
  };
  letGo = () => {
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", end);
    window.removeEventListener("pointercancel", end);
    [store.isCarried, store.target, letGo] = [false, null, null];
  };
  window.addEventListener("pointermove", move);
  window.addEventListener("pointerup", end);
  window.addEventListener("pointercancel", end);
}

/** The user chose another home that is not on screen yet. It goes there once that place appears. */
let awaitsHome = false;

/** Keeps the place it found, and goes to its home when its own place is gone or the user chose a new one. */
function settle(goHome = false): void {
  if (store.isCarried) return;
  const isHere = on.value !== null && available.value.includes(on.value);
  const from = whereNow();
  const wantsHome = available.value.includes(home.value);
  const toHome = (goHome || awaitsHome) && wantsHome;
  const place = toHome
    ? home.value
    : isHere
      ? on.value
      : wantsHome
        ? home.value
        : from
          ? placeFor(from)
          : (available.value[0] ?? null);
  if (toHome) awaitsHome = false;
  // It is on its way already.
  if (place && place === heading) return;
  if (!place) {
    stop();
    on.value = air.value = null;
  } else if (place !== on.value) {
    if (!from || isMotionOff()) {
      land(place, spots.get(place) ?? farthest(place));
      if (isMotionOff()) standStill();
      else begin(quietAct());
    } else {
      // One that sleeps goes on with it there.
      const next = pose.value === "sleep" ? quietAct : moodAct;
      begin(inOrder(() => travelTo(place, isHere ? spots.get(place) : undefined), next));
    }
  } else x.value = within(x.value, farthest());
}
let settling: ReturnType<typeof setTimeout> | undefined;
// The next chat brings its own message box a moment later.
watch(
  [() => available.value.join(), home],
  ([, nowHome], before) => {
    if (before !== undefined && nowHome !== before[1]) awaitsHome = true;
    clearTimeout(settling);
    settling = setTimeout(() => settle(), 80);
  },
  { immediate: true },
);
watch(
  () => perch.value?.room,
  () => (x.value = within(x.value, perch.value ? farthest() : x.value)),
);

watch([() => mood, () => chat, () => settings.animations], ([, now], [, before]) => {
  if (!on.value || store.isCarried) return;
  if (isMotionOff()) {
    // It does not stay in the air.
    if (air.value) land(on.value, x.value);
    standStill();
  } else if (!air.value) begin(now === before ? moodAct() : quietAct());
});

onBeforeUnmount(() => {
  letGo?.();
  clearTimeout(settling);
  stop();
});
</script>

<template>
  <!-- In its place it lies below the menus, and in the air above the views. -->
  <Teleport v-if="air || perch" :to="air ? 'body' : perch!.element">
    <!-- Not a stop for the keyboard, and it leaves the focus where it is. The settings have its places too. -->
    <button
      type="button"
      class="cat"
      :class="{ air }"
      tabindex="-1"
      aria-label="Cat"
      :style="look"
      @mousedown.prevent
      @pointerdown="handlePress"
    />
  </Teleport>
</template>

<style scoped>
.cat {
  position: absolute;
  bottom: calc(-1 * var(--drop));
  left: 0;
  width: 32px;
  height: 32px;
  padding: 0;
  border: 0;
  outline: none;
  background: url("../../assets/neko/neko.gif") no-repeat;
  image-rendering: pixelated;
  cursor: grab;
  /* Also in a line that lets the pointer through, to move the window. */
  pointer-events: auto;
  touch-action: none;
  transition: transform 110ms linear;
}

.air {
  position: fixed;
  inset: 0 auto auto 0;
  z-index: 50;
  cursor: grabbing;
  transition: none;
}
</style>
