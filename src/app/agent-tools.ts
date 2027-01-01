import { watch, type Ref } from "vue";
import { useSettingsStore } from "../lib/settings";
import type { AppReply } from "../features/chat/agents/agent";
import { useAgentsStore } from "../features/chat/agents/agents-store";
import { formatChatTranscript, searchChatTranscript, taggedChatIds } from "../features/chat/chat-transcript";
import { useChatsStore, type Chat } from "../features/chat/chats-store";
import type { DrawingWish } from "../features/diagrams/agent-drawing";
import { useDrawingsStore } from "../features/diagrams/drawings-store";
import type { Device, Found, Orientation } from "../features/devices/api";
import { useDevicesStore } from "../features/devices/devices-store";
import { hubPointOfPixels, ORIENTATIONS, type Geometry } from "../features/devices/geometry";
import { useOpenFilesStore } from "../features/editor/open-files-store";
import { useProjectStore } from "../features/project/project-store";
import { terminalApi } from "../features/terminal/api";
import { useTerminalsStore } from "../features/terminal/terminals-store";
import { useWebStore } from "../features/web/web-store";
import { useSpacesStore } from "./side/spaces-store";
import type { ViewId } from "./views";

/** Of the end of a terminal. An agent pays for each word. */
const MOST_LINES = 200;
const LOCAL = ["localhost", "127.0.0.1", "[::1]"];

type Input = Record<string, unknown>;

const wordOf = (input: Input, key: string) => {
  const value = input[key];
  return typeof value === "string" && value.trim() ? value.trim() : undefined;
};

const sleep = (ms: number) => new Promise((resolve) => window.setTimeout(resolve, ms));

/** Longer than the first look of a simulator that just started. */
const OPEN_TIME = 100_000;
const READY_TIME = 20_000;
/** After a tap, a field takes a moment to take keys, and nothing tells when it does. */
const FIELD_TIME = 600;
const CHECK = "Check with app_simulator_screenshot";
/** How a platform and its devices are named to an agent. */
const KIND = { ios: "iOS simulator", android: "Android emulator" };
const EITHER = "iOS simulator or Android emulator";

/**
 * The tools of the app for the agents. Keep in step with `src-tauri/src/agents/app_tools.rs`, which describes them.
 * They ask the user nothing, so none may do more than draw, show and add notes. Commands that the app runs for an
 * agent ask by themselves and never come here, see `app_tasks.rs`.
 */
export function setUpAgentTools(activeView: Ref<ViewId>): void {
  const chats = useChatsStore();
  const drawings = useDrawingsStore();
  const spaces = useSpacesStore();
  const files = useOpenFilesStore();
  const terminals = useTerminalsStore();
  const web = useWebStore();
  const projects = useProjectStore();
  const devices = useDevicesStore();
  const settings = useSettingsStore();

  /** The terminals that each chat opened. It must not read those of the user. */
  const own = new Map<number, string>();

  /** Beside what the user looks at. In another project, it would show nothing that belongs there. */
  const canShow = (chat: Chat) => chat.project === projects.openPath;

  /** The drawing that an agent showed beside the chat last. It fills the center as soon as the user goes to the drawings. */
  let shownDrawing: string | null = null;
  watch(activeView, (view) => {
    if (view !== "graph" || !shownDrawing) return;
    const drawing = drawings.drawingOf(shownDrawing);
    if (drawing?.project !== projects.openPath) return;
    if (drawings.aside.has(shownDrawing)) drawings.open(shownDrawing);
    shownDrawing = null;
  });

  async function showDrawing(chat: Chat, name: string): Promise<void> {
    await drawings.load();
    const drawing = drawings.drawings.find((drawing) => drawing.name === name);
    if (!drawing || (activeView.value === "graph" && drawings.active?.id === drawing.id)) return;
    if (!canShow(chat)) return;
    await spaces.show(
      "draw",
      () => drawings.setAside(drawing.id),
      () => drawing.id,
    );
    if (activeView.value !== "graph") shownDrawing = drawing.id;
  }

  async function draw(chat: Chat, { name: _, ...wish }: Input, name: string): Promise<string> {
    // Loaded on first use, because few chats draw.
    const { adviceOn, changeDrawing, loadFont, outline } = await import("../features/diagrams/agent-drawing");
    await loadFont();
    const made = await drawings.rewrite(chat.project, name, (elements) => changeDrawing(elements, wish as DrawingWish));
    await showDrawing(chat, made.name);
    const advice = adviceOn(made.elements);
    const words = `“${made.name}” is drawn, in .kraken/drawings/${made.name}.opendraw. It has:\n${outline(made.elements)}`;
    return advice ? `${words}\n\n${advice}` : words;
  }

  async function read(chat: Chat, wanted?: string): Promise<string> {
    if (!wanted) {
      const names = await drawings.names(chat.project);
      return names.length > 0 ? names.map((name) => `- ${name}`).join("\n") : "This project has no drawings yet.";
    }
    const { outline, tieLooseArrows } = await import("../features/diagrams/agent-drawing");
    return outline(tieLooseArrows(await drawings.elementsOf(chat.project, wanted)));
  }

  async function show(chat: Chat, input: Input): Promise<string> {
    const [file, drawing, page] = ["file", "drawing", "page"].map((key) => wordOf(input, key));
    if ([file, drawing, page, input.changes === true || undefined].filter(Boolean).length !== 1)
      throw new Error("Give exactly one of file, drawing, page and changes.");
    if (!canShow(chat)) throw new Error("The user looks at another project now. Tell them in the chat instead.");
    if (drawing) {
      const known = await drawings.find(chat.project, drawing);
      if (!known) throw new Error(`There is no drawing “${drawing}”.`);
      await showDrawing(chat, known.name);
      return "The user sees it.";
    }
    if (page) {
      const url = URL.canParse(page) ? new URL(page) : null;
      if (!url || !["http:", "https:"].includes(url.protocol) || !LOCAL.includes(url.hostname) || url.username)
        throw new Error(
          "Only pages of this computer can be shown, such as http://localhost:3000. Give the user a link instead.",
        );
      const known = web.besidePages.find((other) => other.url === url.href && !other.agent);
      let id = known?.id ?? "";
      await spaces.show(
        "web",
        () => (known ? web.step(id, "reload") : (id = web.create(url.href, true) ?? "")),
        () => id,
      );
      return "The page opens beside the chat.";
    }
    const root = chat.worktree ?? chat.project;
    if (root !== projects.folder)
      throw new Error("The user looks at another worktree now. Tell them in the chat instead.");
    if (!file) {
      if (activeView.value !== "changes") await spaces.showChanges();
      return "The user sees the changes.";
    }
    const path = (file.startsWith(`${root}/`) ? file.slice(root.length + 1) : file).replace(/^\.\//, "");
    const line = Number(input.line);
    const place = Number.isInteger(line) && line > 0 ? { line, column: 0, length: 0 } : undefined;
    // In the editor it is in front already.
    if (activeView.value === "editor" && files.activePath === path) await files.open(path, place);
    else
      await spaces.show(
        "files",
        () => files.openAside(path, place),
        () => `${root}/${path}`,
      );
    if (!files.fileOf(path)) throw new Error(files.error ?? `“${path}” could not be opened.`);
    return "The user sees it.";
  }

  async function openTerminal(chat: Chat, command: string): Promise<string> {
    if ((chat.worktree ?? chat.project) !== projects.folder)
      throw new Error("The user looks at another project now. Give them the command in the chat.");
    let id = 0;
    await spaces.show(
      "terminal",
      async () => (id = await terminals.openAside()),
      () => String(id),
    );
    own.set(id, chat.id);
    await terminalApi.input(id, { type: "text", text: command });
    return `Terminal ${id} has the command. It runs when the user presses Enter.`;
  }

  async function readTerminal(chat: Chat, id: number): Promise<string> {
    if (own.get(id) !== chat.id) throw new Error("You can read only the terminals that you opened in this chat.");
    if (!terminals.tabOf(id)) throw new Error("The user closed this terminal.");
    const lines = (await terminalApi.text(id)).trimEnd().split("\n");
    return `${lines.slice(-MOST_LINES).join("\n") || "It is empty."}\n\n${(await terminalApi.isBusy(id)) ? "A command runs in it." : "No command runs in it."}`;
  }

  async function readChat(chat: Chat, input: Input): Promise<string> {
    const id = wordOf(input, "chat");
    if (!id) throw new Error("Give the id of the tagged chat.");
    let before: number | undefined;
    if (input.before !== undefined && input.before !== null) {
      const value = Number(input.before);
      if (!Number.isInteger(value) || value < 1) throw new Error("before must be a positive message number.");
      before = value;
    }
    if (input.search !== undefined && input.search !== null && typeof input.search !== "string") {
      throw new Error("search must be text.");
    }
    const search = wordOf(input, "search");
    if (typeof input.search === "string" && !search) throw new Error("Give the words to search for.");

    // Derive allowed chat ids from this chat's messages so the check survives restarts.
    await chats.loadMessages(chat);
    // A message that the agent got in the middle of its reply stays in the queue until it tells that it read it.
    const sent = chat.queue.filter((message) => chat.steering.includes(message.id));
    if (!taggedChatIds([...chat.messages, ...sent]).has(id)) {
      throw new Error(
        "You can read only chats that the user tagged in this chat. Ask the user to mention that chat with @ in this chat first.",
      );
    }
    const target = chats.chatOf(id);
    if (!target) throw new Error("This chat is no longer there.");
    const agents = useAgentsStore();
    return chats.hold(target.id, async () => {
      await chats.loadMessages(target);
      const agentName = agents.agentOf(target.setup).name;
      return search
        ? searchChatTranscript(target, { currentProject: chat.project, agentName, query: search, before })
        : formatChatTranscript(target, { currentProject: chat.project, agentName, before });
    });
  }

  /** What is missing before any simulator can run, in words for the agent. */
  function missingOf(found: Found | null): string | null {
    if (found?.kind === "devices") return null;
    if (found?.kind === "noXcode")
      return "Neither Xcode (for iOS simulators) nor the Android SDK (for Android emulators) is installed. Tell the user.";
    if (found?.kind === "noNode")
      return "Node.js and npm are needed to show simulators, and they are not installed. Tell the user.";
    if (found?.kind === "noHub")
      return `The simulator helper is not installed. Tell the user, or run this command in a terminal of KrakenCode: ${found.command}`;
    return devices.problem ?? "No simulators were found.";
  }

  function pickSimulator(list: Device[], wanted?: string): Device | undefined {
    if (!wanted) return list.find((device) => device.isOn) ?? list[0];
    const lower = wanted.toLowerCase();
    return (
      list.find((device) => device.id.toLowerCase() === lower) ??
      list.find((device) => device.name.toLowerCase() === lower) ??
      list.find((device) => device.name.toLowerCase().includes(lower)) ??
      list.find((device) => device.system.toLowerCase() === lower)
    );
  }

  async function listSimulators(): Promise<string> {
    await devices.look();
    const missing = missingOf(devices.found);
    if (missing) return missing;
    const list = devices.devices;
    if (list.length === 0) {
      return `There is no ${EITHER} on this Mac. The user can add one in Xcode → Settings → Components, or in the Device Manager of Android Studio.`;
    }
    const lines = list
      .slice(0, 40)
      .map(
        (device) =>
          `- ${device.name} (${KIND[device.platform]}, ${device.system}, id: ${device.id}, ${device.isOn ? "running" : "off"})`,
      );
    if (list.length > 40) lines.push(`…and ${list.length - 40} more.`);
    return [...lines, ...problemsOf(devices.found)].join("\n");
  }

  const problemsOf = (found: Found | null) => (found?.kind === "devices" ? found.problems : []);

  /** The simulator that each chat opened last. Only one screen is open at a time. */
  const opened = new Map<string, string>();
  /** The chat whose agent opened a simulator while the user was in another one. */
  let hidden: string | null = null;

  /** In the center, or in the space that is in front beside it. */
  const isLookedAt = (chat: Chat) =>
    canShow(chat) &&
    (chats.active?.id === chat.id || (spaces.shown?.app === "chat" && spaces.shown.target === chat.id));

  watch(
    () => chats.active?.id,
    (id) => {
      if (!id || id !== hidden) return;
      hidden = null;
      if (devices.shown?.id === opened.get(id)) void spaces.showApp("simulator");
    },
  );

  /** Two agents on one screen would tap in the work of each other. */
  function refuseShared(chat: Chat): void {
    const { shown } = devices;
    if (!shown || !devices.isInUse(shown.id, chat.id)) return;
    throw new Error(
      `The agent of another chat works in ${shown.name} now, and only one simulator can be open at a time. ` +
        `Do something else first, or tell the user.`,
    );
  }

  async function openSimulator(chat: Chat, input: Input): Promise<string> {
    const wanted = wordOf(input, "device");
    refuseShared(chat);
    await devices.look();
    const missing = missingOf(devices.found);
    if (missing) throw new Error(missing);
    const list = devices.devices;
    const found = pickSimulator(list, wanted);
    if (!found) {
      const names = list.map((one) => one.name).join(", ") || "none";
      const problems = problemsOf(devices.found).join(" ");
      throw new Error(`There is no ${EITHER} “${wanted}”. There are: ${names}. ${problems}`.trim());
    }
    const device = found.isOn ? found : await devices.boot(found.id);
    // The start takes long enough for another agent to come first, or for the user to go to another chat.
    refuseShared(chat);
    const isSeen = isLookedAt(chat);
    if (isSeen) await spaces.showApp("simulator");
    hidden = isSeen ? null : chat.id;
    opened.set(chat.id, device.id);
    devices.show(device);
    devices.usedByAgent(chat.id, () => chat.isWorking);
    await devices.waitReady(OPEN_TIME);
    devices.touch();
    const geo = devices.geometry;
    if (!geo) throw new Error("The simulator did not show its screen in time.");
    const shape = geo.width >= geo.height ? "landscape" : "portrait";
    return (
      `${device.name} (${device.system}) is open in the Simulator beside this chat. ` +
      (isSeen ? "" : "The user is in another chat, and sees it when they come back. ") +
      `Its screen is ${geo.width}×${geo.height} pixels, ${shape}. ` +
      `Call app_simulator_screenshot to see it before you act.`
    );
  }

  async function readySimulator(chat: Chat): Promise<{ device: Device; geometry: Geometry }> {
    const device = devices.shown;
    if (!device) throw new Error("No simulator is open. Call app_simulator_open first.");
    refuseShared(chat);
    const mine = opened.get(chat.id);
    if (mine && mine !== device.id)
      throw new Error(`${device.name} is open now, and not the one that you opened. Call app_simulator_open again.`);
    devices.touch();
    devices.usedByAgent(chat.id, () => chat.isWorking);
    await devices.waitReady(READY_TIME);
    devices.touch();
    const geometry = devices.geometry;
    if (!geometry) throw new Error("The simulator has no screen yet.");
    return { device, geometry };
  }

  function pointOf(input: Input, keys: [string, string], geometry: Geometry) {
    const [x, y] = keys.map((key) => Number(input[key]));
    if (!Number.isFinite(x) || !Number.isFinite(y))
      throw new Error(`Give ${keys[0]} and ${keys[1]}, in pixels of the picture from app_simulator_screenshot.`);
    return { x, y, point: hubPointOfPixels(x, y, geometry) };
  }

  async function tapSimulator(chat: Chat, input: Input): Promise<string> {
    const { geometry } = await readySimulator(chat);
    const { x, y, point } = pointOf(input, ["x", "y"], geometry);
    await devices.send({ kind: "touch", phase: "begin", ...point });
    await sleep(60);
    await devices.send({ kind: "touch", phase: "end", ...point });
    return `Tapped at (${Math.round(x)}, ${Math.round(y)}).`;
  }

  async function swipeSimulator(chat: Chat, input: Input): Promise<string> {
    const { geometry } = await readySimulator(chat);
    const from = pointOf(input, ["fromX", "fromY"], geometry);
    const to = pointOf(input, ["toX", "toY"], geometry);
    const asked = Number(input.ms);
    const ms = Number.isFinite(asked) && asked > 0 ? Math.min(2_000, Math.max(80, asked)) : 250;
    const steps = 12;
    await devices.send({ kind: "touch", phase: "begin", ...from.point });
    for (let step = 1; step <= steps; step++) {
      await sleep(ms / steps);
      const t = step / steps;
      const x = from.point.x + (to.point.x - from.point.x) * t;
      const y = from.point.y + (to.point.y - from.point.y) * t;
      await devices.send({ kind: "touch", phase: step === steps ? "end" : "move", x, y });
    }
    return `Swiped from (${Math.round(from.x)}, ${Math.round(from.y)}) to (${Math.round(to.x)}, ${Math.round(to.y)}).`;
  }

  async function typeSimulator(chat: Chat, input: Input): Promise<string> {
    await readySimulator(chat);
    const key = wordOf(input, "key");
    const text = typeof input.text === "string" ? input.text : "";
    if (!key && !text) throw new Error("Give the text to type, or a key.");
    await devices.waitSettled(FIELD_TIME);
    if (key) {
      const times = Number(input.times ?? 1);
      await devices.typeKey(key, times);
      return `Sent ${key}${times === 1 ? "" : ` ${times} times`}. ${CHECK} what it did.`;
    }
    const count = await devices.typeText(text);
    return `Sent the keys of ${count} characters to the field that has the focus. ${CHECK} that they arrived.`;
  }

  async function launchSimulator(chat: Chat, input: Input): Promise<string> {
    await readySimulator(chat);
    const url = wordOf(input, "url");
    const bundleId = wordOf(input, "bundleId");
    await devices.launch(url, bundleId);
    return `${url ? `Opened ${url}` : `Started ${bundleId}`}. ${CHECK} what it shows.`;
  }

  async function buttonSimulator(chat: Chat, input: Input): Promise<string> {
    await readySimulator(chat);
    const button = wordOf(input, "button");
    if (button !== "home" && button !== "lock" && button !== "app_switcher" && button !== "back")
      throw new Error("Give button: home, lock, app_switcher or, on Android, back.");
    if (button === "back" && !devices.isAndroid)
      throw new Error("iOS has no Back button. Swipe from the left edge, or tap the back button of the app.");
    await devices.send({ kind: "button", button });
    return `Pressed ${button}.`;
  }

  async function rotateSimulator(chat: Chat, input: Input): Promise<string> {
    await readySimulator(chat);
    const wanted = wordOf(input, "orientation");
    let orientation: Orientation;
    if (!wanted) {
      orientation = devices.config?.orientation === "portrait" ? "landscape_left" : "portrait";
    } else if ((ORIENTATIONS as string[]).includes(wanted)) {
      orientation = wanted as Orientation;
    } else {
      throw new Error(
        "Give orientation: portrait, landscape_left, landscape_right or portrait_upside_down, or leave it out to turn between portrait and landscape.",
      );
    }
    const isWrong = await devices.turn(orientation);
    devices.touch();
    const geo = devices.geometry;
    const size = geo ? ` It is now ${geo.width}×${geo.height} pixels.` : "";
    const note = !isWrong
      ? ""
      : devices.isAndroid
        ? " The app on the screen does not turn, so the screen stayed as it was."
        : " The app on the screen does not seem to turn, so it stands sideways or upside down in the screenshot.";
    return `Turned the screen to ${orientation}.${size}${note}`;
  }

  async function screenshotSimulator(chat: Chat): Promise<AppReply> {
    const { device } = await readySimulator(chat);
    const shot = await devices.shot();
    const turn = shot.orientation === "portrait" ? "" : `, ${shot.orientation.replace("_", " ")}`;
    return {
      text:
        `The screen of ${device.name}, ${shot.width}×${shot.height} pixels${turn}. ` +
        `Tap and swipe use these pixels: x from the left, y from the top.`,
      pictures: [{ mediaType: "image/jpeg", data: shot.data }],
    };
  }

  function closeSimulator(chat: Chat): string {
    if (!devices.shown) return "No simulator is open.";
    refuseShared(chat);
    opened.delete(chat.id);
    devices.hide();
    return "The simulator is closed beside the chat. It stays on.";
  }

  chats.appTools = async (chat, tool, input) => {
    if (tool.startsWith("app_simulator_") && !settings.agentsUseSimulator) {
      throw new Error("The user turned off agents using the simulator in the settings. Tell them, and do not use it.");
    }
    const name = wordOf(input, "name");
    if (tool === "app_draw") {
      if (!name) throw new Error("The drawing needs a name.");
      return draw(chat, input, name);
    }
    if (tool === "app_read_drawing") return read(chat, name);
    if (tool === "app_read_chat") return readChat(chat, input);
    if (tool === "app_read_notes") {
      const { readNotes } = await import("../features/scratchpad/notes");
      return (await readNotes(chat.project)) || "The scratchpad is empty.";
    }
    if (tool === "app_add_notes") {
      const text = wordOf(input, "text");
      if (!text) throw new Error("There is nothing to add.");
      const { addNotes } = await import("../features/scratchpad/notes");
      await addNotes(chat.project, text);
      return "It stands at the end of the scratchpad.";
    }
    if (tool === "app_show") return show(chat, input);
    if (tool === "app_open_terminal") return openTerminal(chat, wordOf(input, "command") ?? "");
    if (tool === "app_read_terminal") return readTerminal(chat, Number(input.terminal));
    if (tool === "app_simulator_list") return listSimulators();
    if (tool === "app_simulator_open") return openSimulator(chat, input);
    if (tool === "app_simulator_screenshot") return screenshotSimulator(chat);
    if (tool === "app_simulator_tap") return tapSimulator(chat, input);
    if (tool === "app_simulator_swipe") return swipeSimulator(chat, input);
    if (tool === "app_simulator_type") return typeSimulator(chat, input);
    if (tool === "app_simulator_button") return buttonSimulator(chat, input);
    if (tool === "app_simulator_rotate") return rotateSimulator(chat, input);
    if (tool === "app_simulator_launch") return launchSimulator(chat, input);
    if (tool === "app_simulator_close") return closeSimulator(chat);
    throw new Error(`There is no tool “${tool}”.`);
  };
}
