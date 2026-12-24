import { computed, onScopeDispose, shallowRef, watch } from "vue";

/** A picture of the page. */
interface Frame {
  type: "frame";
  seq: number;
  data: string;
  metadata: { deviceWidth: number; deviceHeight: number };
}

interface Tab {
  title: string;
  url: string;
  active: boolean;
}

/** What `agent-browser` tells, see `agent-browser skills get core --ref streaming`. */
type Told =
  | Frame
  | { type: "status"; connected: boolean }
  | { type: "tabs"; tabs: Tab[] }
  | { type: "url"; url: string }
  | { type: "console" };

const RETRY_TIME = 1000;

/**
 * The live picture of the browser of a chat. `gone` is called when the browser was closed.
 * It gets a new picture only after `drawn`, so a slow page never falls behind.
 */
export function useBrowserScreen(port: () => number, fps: number, gone: () => void) {
  const frame = shallowRef<Frame | null>(null);
  const tab = shallowRef<Tab | null>(null);
  let socket: WebSocket | null = null;
  let retry: number | undefined;

  function connect() {
    let wasOpen = false;
    const own = new WebSocket(`ws://127.0.0.1:${port()}/?pacing=ack&maxFps=${fps}`);
    socket = own;
    own.onopen = () => (wasOpen = true);
    own.onmessage = ({ data }) => {
      const told = JSON.parse(data as string) as Told;
      if (told.type === "frame") frame.value = told;
      else if (told.type === "tabs") tab.value = told.tabs.find(({ active }) => active) ?? null;
      else if (told.type === "url" && tab.value) tab.value = { ...tab.value, url: told.url };
      else if (told.type === "status" && !told.connected) frame.value = null;
    };
    own.onclose = () => {
      if (socket !== own) return;
      // The first try can fail, and one that was there can be gone for good.
      if (wasOpen) retry = window.setTimeout(connect, RETRY_TIME);
      else gone();
    };
  }

  function close() {
    window.clearTimeout(retry);
    const own = socket;
    socket = null;
    own?.close();
  }

  watch(
    port,
    () => {
      close();
      connect();
    },
    { immediate: true },
  );
  onScopeDispose(close);

  function send(message: object) {
    if (socket?.readyState === WebSocket.OPEN) socket.send(JSON.stringify(message));
  }

  return {
    picture: computed(() => frame.value && `data:image/jpeg;base64,${frame.value.data}`),
    size: computed(() => frame.value?.metadata ?? null),
    title: computed(() => tab.value?.title || address(tab.value?.url ?? "")),
    address: computed(() => address(tab.value?.url ?? "")),
    drawn: () => frame.value && send({ type: "ack", seq: frame.value.seq }),
    send,
  };
}

/** Without what every address has. */
function address(url: string): string {
  return url === "about:blank" ? "" : url.replace(/^https?:\/\//, "").replace(/\/$/, "");
}
