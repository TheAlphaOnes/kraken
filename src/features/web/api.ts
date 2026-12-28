/** The typed edge to `src-tauri/src/web_pages.rs`, and to the browsers of the agents in `servers/browser.rs`. */
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";

export interface Place {
  x: number;
  y: number;
  width: number;
  height: number;
}

export type Step = "back" | "forward" | "reload";

/** What the user does with the browser of an agent. */
export type AgentStep = { type: "go"; url: string } | { type: Step } | { type: "showTab" | "closeTab"; tab: string };

export type WebEvent = { id: string } & (
  | { type: "loading" | "loaded" | "wanted"; url: string }
  | { type: "title"; title: string }
  | { type: "key"; code: string }
  | { type: "problem"; message: string }
);

export const webApi = {
  /** `false` when the page was there already. */
  open: (id: string, url: string, profile: string | null) => invoke<boolean>("web_open", { id, url, profile }),
  show: (id: string, place: Place) => invoke<void>("web_show", { id, place }),
  hide: (id: string) => invoke<void>("web_show", { id, place: null }),
  hideAll: () => invoke<void>("web_show", { id: null, place: null }),
  /** `null` gives the keys back to the app. */
  focus: (id: string | null) => invoke<void>("web_focus", { id }),
  go: (id: string, url: string) => invoke<void>("web_go", { id, url }),
  step: (id: string, step: Step) => invoke<void>("web_step", { id, step }),
  look: (id: string) => invoke<{ url: string | null; canGoBack: boolean; canGoForward: boolean }>("web_look", { id }),
  close: (id: string) => invoke<void>("web_close", { id }),
  /** Removes the cookies, the logins and the cache of a profile. */
  clear: (profile: string | null) => invoke<void>("web_clear", { profile }),
  /** Deletes all that a profile kept. */
  removeProfile: (profile: string) => invoke<void>("web_remove_profile", { profile }),
  /** Fails with the reason why the server of an address does not answer. */
  probe: (url: string) => invoke<void>("web_probe", { url }),
  /** `port` is where the browser of the agent shows its picture. Ends when the page has loaded. */
  stepAgent: (port: number, step: AgentStep) => invoke<void>("browser_step", { port, step }),
  closeAgent: (port: number) => invoke<void>("browser_close", { port }),
  openOutside: (url: string) => openUrl(url),
  onEvent: (handle: (event: WebEvent) => void) => listen<WebEvent>("web-page", ({ payload }) => handle(payload)),
};
