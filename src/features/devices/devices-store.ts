import { defineStore } from "pinia";
import { computed, shallowRef } from "vue";
import { deviceApi, type Device, type Found, type Orientation, type Say, type ScreenMessage } from "./api";
import { base64Of, geometryOf, jpegSize, looksAlike, uprightJpeg, type Geometry, type ScreenConfig } from "./geometry";
import { charKey, isAndroidChar, keycodeOf, NAMED_KEYS, usageOf } from "./keys";
import { openVideo, type Video } from "./video";

const BOOT_TIME = 90_000;
const POLL_TIME = 700;
/** How long a screen stays open after nobody looks, without an agent using it. */
const IDLE_TIME = 45_000;
/** Without a new picture for this long, the screen stands still. */
const QUIET_TIME = 350;
/** A clock or a video never stands still, so the newest picture counts after this long. */
const SETTLE_LIMIT = 3_000;
/** So long after an agent used a simulator, stopping it asks first. */
const RECENT_USE = 5 * 60_000;
const LONGEST_TEXT = 2_000;
/** Without a picture from the video of an emulator for this long, none will come. */
const FIRST_PICTURE_TIME = 15_000;
const SHIFT = 225;

const sleep = (ms: number) => new Promise((resolve) => window.setTimeout(resolve, ms));

/** The iOS simulators and Android emulators of this computer, and the live screen of the one that is open. */
export const useDevicesStore = defineStore("devices", () => {
  const found = shallowRef<Found | null>(null);
  const isLoading = shallowRef(false);
  const problem = shallowRef<string | null>(null);
  let asking: Promise<void> | null = null;

  /** The simulator that the Simulator space shows. */
  const shown = shallowRef<Device | null>(null);
  const config = shallowRef<ScreenConfig | null>(null);
  /** The size of the pictures themselves, which may differ from the size that the hub reports. */
  const rawSize = shallowRef<{ width: number; height: number } | null>(null);
  /** The picture that the page shows, as an object URL. */
  const picture = shallowRef<string | null>(null);
  /** In place of `picture` for an emulator: the canvas of its video, once there is a picture on it. */
  const canvas = shallowRef<HTMLCanvasElement | null>(null);
  const isReady = shallowRef(false);
  const isConnecting = shallowRef(false);
  const screenProblem = shallowRef<string | null>(null);
  const inputProblem = shallowRef<string | null>(null);
  /** Goes up with each picture from the hub. */
  const frameCount = shallowRef(0);

  let screenId: number | null = null;
  let generation = 0;
  let latest: ArrayBuffer | null = null;
  let video: Video | null = null;
  let firstPictureTimer: number | undefined;
  let latestAt = 0;
  let lastInputAt = 0;
  let needsDrawn = false;
  let currentUrl: string | null = null;
  let oldUrl: string | null = null;
  /** How many DeviceScreens are visible now. */
  let watching = 0;
  let idleTimer: number | undefined;
  let lastAgentAt = 0;
  const waiters = new Set<() => void>();
  /** Which simulators start or stop now. It stays here, so that leaving the list loses nothing. */
  const busy = shallowRef<ReadonlyMap<string, "start" | "stop">>(new Map());
  /** Why the last start or stop of a simulator failed. */
  const failures = shallowRef<ReadonlyMap<string, string>>(new Map());
  const booting = new Map<string, Promise<Device>>();
  /** The chats whose agents used a simulator, and when. */
  const agentUses = new Map<string, Map<string, { at: number; isWorking: () => boolean }>>();
  let typing: Promise<unknown> = Promise.resolve();

  const isAndroid = computed(() => shown.value?.platform === "android");
  const devices = computed<Device[]>(() => (found.value?.kind === "devices" ? found.value.devices : []));
  const geometry = computed<Geometry | null>(() => {
    const current = config.value;
    if (!current) return null;
    const size = rawSize.value;
    return geometryOf({
      width: size?.width ?? current.width,
      height: size?.height ?? current.height,
      orientation: current.orientation,
      video: current.video,
    });
  });

  function wake() {
    for (const waiter of [...waiters]) waiter();
  }

  /** Waits until `check` holds or the time is over. False when it did not. */
  function waitUntil(check: () => boolean, timeoutMs: number): Promise<boolean> {
    return new Promise((resolve) => {
      if (check()) return resolve(true);
      let timer: number | undefined;
      let waiter: () => void;
      const finish = () => {
        if (timer !== undefined) window.clearTimeout(timer);
        waiters.delete(waiter);
        resolve(check());
      };
      waiter = () => {
        if (check()) finish();
      };
      waiters.add(waiter);
      timer = window.setTimeout(finish, timeoutMs);
    });
  }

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

  const withEntry = <T>(map: ReadonlyMap<string, T>, id: string, value: T | null) => {
    const next = new Map(map);
    if (value === null) next.delete(id);
    else next.set(id, value);
    return next;
  };

  /** Keeps what happens to a simulator, and why it failed, for the list. */
  async function change<T>(id: string, what: "start" | "stop", work: () => Promise<T>): Promise<T> {
    busy.value = withEntry(busy.value, id, what);
    failures.value = withEntry(failures.value, id, null);
    try {
      return await work();
    } catch (reason) {
      failures.value = withEntry(failures.value, id, reason instanceof Error ? reason.message : String(reason));
      throw reason;
    } finally {
      busy.value = withEntry(busy.value, id, null);
    }
  }

  async function untilOn(id: string): Promise<Device> {
    await deviceApi.start(id);
    const until = Date.now() + BOOT_TIME;
    while (true) {
      await sleep(POLL_TIME);
      await look();
      if (problem.value) throw new Error(problem.value);
      const current = devices.value.find((device) => device.id === id);
      // While one platform cannot be listed, its devices are missing and not gone.
      const isHidden = found.value?.kind === "devices" && found.value.problems.length > 0;
      if (!current && !isHidden) throw new Error("The simulator is no longer in the list.");
      if (current?.isOn) return current;
      if (Date.now() >= until) throw new Error("The simulator did not finish starting. Try again.");
    }
  }

  /** Starts a stopped simulator and waits until it runs. The user and an agent share one start. */
  function boot(id: string): Promise<Device> {
    let work = booting.get(id);
    if (!work) {
      work = change(id, "start", () => untilOn(id)).finally(() => booting.delete(id));
      booting.set(id, work);
    }
    return work;
  }

  function stop(id: string): Promise<void> {
    return change(id, "stop", async () => {
      await deviceApi.stop(id);
      await look();
    });
  }

  /** An agent of this chat uses the simulator that is shown. */
  function usedByAgent(chat: string, isWorking: () => boolean) {
    const id = shown.value?.id;
    if (!id) return;
    const uses = agentUses.get(id) ?? new Map();
    agentUses.set(id, uses.set(chat, { at: Date.now(), isWorking }));
  }

  /** Whether an agent of a chat that still works used it a moment ago. Without the agent of `except`. */
  function isInUse(id: string, except?: string): boolean {
    return [...(agentUses.get(id) ?? [])].some(
      ([chat, { at, isWorking }]) => chat !== except && Date.now() - at < RECENT_USE && isWorking(),
    );
  }

  function releasePictures() {
    if (oldUrl) URL.revokeObjectURL(oldUrl);
    if (currentUrl) URL.revokeObjectURL(currentUrl);
    oldUrl = null;
    currentUrl = null;
    picture.value = null;
  }

  function showPicture(bytes: ArrayBuffer) {
    const next = URL.createObjectURL(new Blob([bytes], { type: "image/jpeg" }));
    if (oldUrl) URL.revokeObjectURL(oldUrl);
    oldUrl = currentUrl;
    currentUrl = next;
    picture.value = next;
  }

  /** The page has drawn the newest picture, so the one before it can go. */
  function pictureLoaded() {
    if (oldUrl) {
      URL.revokeObjectURL(oldUrl);
      oldUrl = null;
    }
  }

  /** A new picture, of either kind. */
  function arrived() {
    latestAt = Date.now();
    frameCount.value++;
    wake();
  }

  function startVideo(run: number) {
    try {
      video = openVideo({
        drew: (width, height) => {
          if (run !== generation) return;
          if (rawSize.value?.width !== width || rawSize.value.height !== height) rawSize.value = { width, height };
          window.clearTimeout(firstPictureTimer);
          canvas.value = video?.canvas ?? null;
          arrived();
        },
        resync: () => {
          // Not through `send`, which counts as input.
          if (run !== generation || screenId === null) return;
          void deviceApi.say(screenId, { kind: "refresh" }).catch((reason) => {
            if (run === generation) fail(String(reason));
          });
        },
        failed: (message) => {
          if (run === generation) fail(message);
        },
      });
    } catch (reason) {
      fail(reason instanceof Error ? reason.message : String(reason));
      return;
    }
    firstPictureTimer = window.setTimeout(() => {
      if (run === generation) fail("No video came from the emulator.");
    }, FIRST_PICTURE_TIME);
  }

  function requestDrawn() {
    if (!needsDrawn || screenId === null) return;
    needsDrawn = false;
    const id = screenId;
    void deviceApi.drawn(id).catch((reason) => {
      if (screenId === id) fail(reason instanceof Error ? reason.message : String(reason));
    });
  }

  function onPicture(bytes: ArrayBuffer) {
    if (video) {
      video.feed(bytes);
    } else {
      latest = bytes;
      const size = jpegSize(bytes);
      if (size) rawSize.value = size;
      if (watching > 0) showPicture(bytes);
      arrived();
    }
    needsDrawn = true;
    requestDrawn();
  }

  function openScreen() {
    const device = shown.value;
    if (!device || screenId !== null || isConnecting.value) return;
    const run = ++generation;
    isConnecting.value = true;
    screenProblem.value = null;
    inputProblem.value = null;
    const onMessage = (message: ScreenMessage) => {
      if (run !== generation) return;
      // Rust sends a raw body as an ArrayBuffer and the rest as parsed JSON.
      if (message instanceof ArrayBuffer) {
        onPicture(message);
        return;
      }
      if (message.kind === "config") {
        const { width, height, orientation } = message;
        config.value = { width, height, orientation, video: message.video };
        if (message.video && !video) startVideo(run);
        wake();
      } else if (message.kind === "problem") {
        inputProblem.value = message.message;
      } else if (message.kind === "failed") {
        fail(message.message);
      }
    };
    deviceApi
      .open(device.id, onMessage)
      .then((id) => {
        if (run !== generation) {
          void deviceApi.close(id).catch((reason) => console.error("Could not close the simulator screen.", reason));
          return;
        }
        screenId = id;
        isConnecting.value = false;
        isReady.value = true;
        requestDrawn();
        wake();
      })
      .catch((reason) => {
        if (run !== generation) return;
        isConnecting.value = false;
        screenProblem.value = reason instanceof Error ? reason.message : String(reason);
        wake();
      });
  }

  function closeScreen() {
    generation++;
    isConnecting.value = false;
    isReady.value = false;
    const id = screenId;
    screenId = null;
    needsDrawn = false;
    latest = null;
    latestAt = 0;
    window.clearTimeout(firstPictureTimer);
    video?.close();
    video = null;
    canvas.value = null;
    releasePictures();
    config.value = null;
    rawSize.value = null;
    if (id !== null) {
      void deviceApi.close(id).catch((reason) => console.error("Could not close the simulator screen.", reason));
    }
    wake();
  }

  function fail(message: string) {
    closeScreen();
    screenProblem.value = message;
    wake();
  }

  function clearIdle() {
    if (idleTimer !== undefined) {
      window.clearTimeout(idleTimer);
      idleTimer = undefined;
    }
  }

  /** Closes the screen when nobody looks at it and no agent used it for a while. */
  function scheduleIdle() {
    clearIdle();
    idleTimer = window.setTimeout(() => {
      idleTimer = undefined;
      if (watching > 0 || !shown.value) return;
      // A waiter is an agent in the middle of a call.
      if (waiters.size > 0 || Date.now() - lastAgentAt < IDLE_TIME) {
        scheduleIdle();
        return;
      }
      closeScreen();
    }, IDLE_TIME);
  }

  /** A use while nobody looks starts the idle time again, or the screen would stay open for ever. */
  function keepOpen() {
    clearIdle();
    if (watching === 0) scheduleIdle();
  }

  /** The Simulator space shows this device, and its screen opens. */
  function show(device: Device) {
    lastAgentAt = Date.now();
    const isOpenAlready =
      shown.value?.id === device.id && screenProblem.value === null && (screenId !== null || isConnecting.value);
    if (!isOpenAlready) closeScreen();
    shown.value = device;
    keepOpen();
    if (isOpenAlready) return;
    screenProblem.value = null;
    inputProblem.value = null;
    openScreen();
  }

  /** Back to the list of simulators. */
  function hide() {
    shown.value = null;
    screenProblem.value = null;
    inputProblem.value = null;
    closeScreen();
    clearIdle();
  }

  function retry() {
    if (!shown.value) return;
    closeScreen();
    screenProblem.value = null;
    inputProblem.value = null;
    openScreen();
  }

  /** A DeviceScreen came into view, or went out of it. */
  function setWatching(visible: boolean) {
    if (visible) {
      watching++;
      clearIdle();
      if (latest) showPicture(latest);
      if (shown.value && screenId === null && !isConnecting.value && screenProblem.value === null) openScreen();
    } else {
      watching = Math.max(0, watching - 1);
      if (watching === 0) scheduleIdle();
    }
  }

  /** An agent uses the screen now, so it stays open. */
  function touch() {
    lastAgentAt = Date.now();
    keepOpen();
    if (shown.value && screenId === null && !isConnecting.value && screenProblem.value === null) openScreen();
  }

  async function send(say: Say): Promise<void> {
    const id = screenId;
    if (id === null) throw new Error("The simulator is not ready.");
    try {
      await deviceApi.say(id, say);
      lastInputAt = Date.now();
      if (screenId === id) {
        inputProblem.value = null;
        keepOpen();
      }
    } catch (reason) {
      const message = reason instanceof Error ? reason.message : String(reason);
      if (screenId === id) inputProblem.value = message;
      throw new Error(message);
    }
  }

  async function pressKeycode(keycode: number) {
    await send({ kind: "keycode", down: true, keycode });
    await send({ kind: "keycode", down: false, keycode });
    await sleep(10);
  }

  async function pressKey(usage: number, shiftedAs?: string) {
    if (shiftedAs !== undefined) await send({ kind: "key", down: true, usage: SHIFT });
    const shifted = shiftedAs === undefined ? {} : { key: shiftedAs, shifted: true };
    await send({ kind: "key", down: true, usage, ...shifted });
    await send({ kind: "key", down: false, usage });
    if (shiftedAs !== undefined) await send({ kind: "key", down: false, usage: SHIFT });
    await sleep(10);
  }

  /** One after the other, so that two texts do not mix, and never into a screen that was opened meanwhile. */
  function inTurn(steps: (() => Promise<void>)[]): Promise<void> {
    const id = screenId;
    const work = typing.then(async () => {
      for (const step of steps) {
        if (screenId !== id) throw new Error("The simulator was closed while the keys were sent.");
        await step();
      }
    });
    typing = work.catch(() => {});
    return work;
  }

  /** Sends the keys of a text, all or none. Returns how many. */
  async function typeText(text: string): Promise<number> {
    if (text.length > LONGEST_TEXT) throw new Error("The text is too long. Type it in parts of 2,000 characters.");
    const chars = [...text].filter((char) => char !== "\r");
    const canType = isAndroid.value ? isAndroidChar : charKey;
    const unknown = [...new Set(chars.filter((char) => !canType(char)))].slice(0, 10).map((char) =>
      // One that cannot be seen is named by its number.
      /[\s\p{C}]/u.test(char) ? `U+${char.codePointAt(0)!.toString(16).toUpperCase().padStart(4, "0")}` : `“${char}”`,
    );
    if (unknown.length > 0) {
      throw new Error(
        `The simulator cannot type ${unknown.join(", ")}. Use ASCII letters, digits, punctuation, spaces and new lines.`,
      );
    }
    await inTurn(
      isAndroid.value
        ? [() => send({ kind: "text", text: chars.join("") })]
        : chars.map((char) => {
            const { usage, shift } = charKey(char)!;
            return () => pressKey(usage, shift ? char : undefined);
          }),
    );
    return chars.length;
  }

  /** Presses a key that an agent named, so often. */
  function typeKey(name: string, times: number): Promise<void> {
    const code = NAMED_KEYS[name];
    const press = isAndroid.value ? () => pressKeycode(keycodeOf(code)!) : () => pressKey(usageOf(code)!);
    return inTurn(Array.from({ length: times }, () => press));
  }

  /** Opens a URL or starts an app in the simulator that is shown. */
  async function launch(url?: string, bundleId?: string): Promise<void> {
    if (!shown.value) throw new Error("No simulator is open. Call app_simulator_open first.");
    await deviceApi.launch(shown.value.id, url, bundleId);
    lastInputAt = Date.now();
  }

  /** Waits until the screen is open, its size is known and it has a picture. */
  async function waitReady(timeoutMs = 30_000): Promise<void> {
    if (!shown.value) throw new Error("No simulator is open. Call app_simulator_open first.");
    if (screenProblem.value) throw new Error(screenProblem.value);
    const hasPicture = () => latest !== null || canvas.value !== null;
    const check = () =>
      (screenId !== null && config.value !== null && hasPicture()) ||
      screenProblem.value !== null ||
      shown.value === null;
    await waitUntil(check, timeoutMs);
    if (screenProblem.value) throw new Error(screenProblem.value);
    if (!shown.value) throw new Error("The simulator was closed.");
    if (screenId === null || config.value === null || !hasPicture()) {
      throw new Error("The simulator did not show its screen in time.");
    }
  }

  /** Waits for a picture newer than `after`. False when none came in time. */
  async function waitFrame(after: number, timeoutMs: number): Promise<boolean> {
    const check = () => frameCount.value > after || screenProblem.value !== null || screenId === null;
    return waitUntil(check, timeoutMs);
  }

  /**
   * Waits until no new picture came for a moment after the last input, so that it shows what the input did.
   * `afterInput` is the least time after that input, such as for a field that was just tapped to take keys.
   */
  async function waitSettled(afterInput = 0): Promise<void> {
    const until = Date.now() + SETTLE_LIMIT;
    while (screenId !== null && screenProblem.value === null) {
      const still = Math.max(latestAt + QUIET_TIME, lastInputAt + Math.max(QUIET_TIME, afterInput));
      const left = Math.min(still, until) - Date.now();
      if (left <= 0) return;
      await waitFrame(frameCount.value, left);
    }
  }

  /** Turns the screen. True when the app on it did not turn with it, so it stands wrong in a screenshot. */
  async function turn(orientation: Orientation): Promise<boolean> {
    const before = latest;
    const isChange = config.value?.orientation !== orientation;
    await send({ kind: "turn", orientation });
    const hasTurned = await waitUntil(
      () => config.value?.orientation === orientation || screenProblem.value !== null || screenId === null,
      3_000,
    );
    if (!hasTurned || config.value?.orientation !== orientation) {
      // An emulator only reports the turn when its picture has the shape, so here the app did not turn.
      return isAndroid.value && screenProblem.value === null && screenId !== null;
    }
    // The picture turns a moment after the hub reports it.
    await sleep(450);
    await waitSettled();
    // The picture of an emulator is always upright.
    if (isAndroid.value) return false;
    // Upright, an app that never turns stands right.
    if (!isChange || orientation === "portrait" || !before || !latest) return false;
    return looksAlike(before, latest);
  }

  /** The screen as it is now, upright. */
  async function upright(): Promise<{ bytes: ArrayBuffer; geometry: Geometry; orientation: Orientation }> {
    const bytes = video && canvas.value ? await video.jpeg() : latest;
    const current = config.value;
    const geo = geometry.value;
    if (!bytes || !current || !geo) throw new Error("The simulator has no picture yet.");
    return { bytes: await uprightJpeg(bytes, geo), geometry: geo, orientation: current.orientation };
  }

  /** A picture of the upright screen, for an agent to look at. */
  async function shot(): Promise<{ data: string; width: number; height: number; orientation: Orientation }> {
    if (!shown.value) throw new Error("No simulator is open. Call app_simulator_open first.");
    await waitReady(20_000);
    await waitSettled();
    const { bytes, geometry: geo, orientation } = await upright();
    return { data: base64Of(bytes), width: geo.width, height: geo.height, orientation };
  }

  /** A picture file of the screen, for the message box. */
  async function photo(): Promise<File> {
    const name = shown.value?.name ?? "Simulator";
    const { bytes } = await upright();
    return new File([bytes], `${name}.jpg`, { type: "image/jpeg" });
  }

  return {
    found,
    isLoading,
    problem,
    look,
    shown,
    config,
    picture,
    canvas,
    isAndroid,
    isReady,
    isConnecting,
    screenProblem,
    inputProblem,
    frameCount,
    devices,
    geometry,
    boot,
    stop,
    busy,
    failures,
    usedByAgent,
    isInUse,
    show,
    hide,
    retry,
    setWatching,
    touch,
    send,
    typeText,
    typeKey,
    launch,
    waitReady,
    waitSettled,
    turn,
    shot,
    photo,
    pictureLoaded,
  };
});
