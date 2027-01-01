import { computed, onScopeDispose, shallowRef, watch } from "vue";
import { shortAddress } from "./address";

/** A picture of the page. */
interface Frame {
  type: "frame";
  seq: number;
  data: string;
  metadata: { deviceWidth: number; deviceHeight: number };
}

export interface Tab {
  tabId: string;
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
 * The live picture of the browser of a chat. `gone` is called when the browser was closed, `told` with the page of its tab.
 * It gets a new picture only after `drawn`, so a slow page never falls behind.
 */
export function useBrowserScreen(
  port: () => number,
  fps: number,
  gone: () => void,
  told: (url: string, title: string) => void,
) {
  const frame = shallowRef<Frame | null>(null);
  const tabs = shallowRef<Tab[]>([]);
  let socket: WebSocket | null = null;
  let retry: number | undefined;

  function connect() {
    let wasOpen = false;
    const own = new WebSocket(`ws://127.0.0.1:${port()}/?pacing=ack&maxFps=${fps}`);
    socket = own;
    own.onopen = () => (wasOpen = true);
    own.onmessage = ({ data }) => {
      const news = JSON.parse(data as string) as Told;
      if (news.type === "frame") {
        // The same picture again never loads again, and without an answer no other one would come.
        const isSame = frame.value?.data === news.data;
        frame.value = news;
        if (isSame) drawn();
      } else if (news.type === "tabs") tabs.value = news.tabs;
      else if (news.type === "url")
        tabs.value = tabs.value.map((tab) => (tab.active ? { ...tab, url: news.url } : tab));
      else if (news.type === "status" && !news.connected) frame.value = null;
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

  watch(tabs, (tabs) => {
    const tab = tabs.find(({ active }) => active);
    if (tab) told(isBlank(tab.url) ? "" : tab.url, nameOf(tab));
  });

  function send(message: object) {
    if (socket?.readyState === WebSocket.OPEN) socket.send(JSON.stringify(message));
  }

  function drawn() {
    if (frame.value) send({ type: "ack", seq: frame.value.seq });
  }

  return {
    picture: computed(() => frame.value && `data:image/jpeg;base64,${frame.value.data}`),
    size: computed(() => frame.value?.metadata ?? null),
    tabs,
    drawn,
    send,
  };
}

const isBlank = (url: string) => url === "about:blank";

/** A page without a title gives its address as one. */
export const nameOf = ({ title, url }: Tab) => (isBlank(url) || !title ? shortAddress(isBlank(url) ? "" : url) : title);
