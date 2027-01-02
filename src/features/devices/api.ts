/** The typed edge to `src-tauri/src/devices/`. Keep in step with its commands. */
import { Channel, invoke } from "@tauri-apps/api/core";

export interface Device {
  id: string;
  name: string;
  /** Such as "iPhone 17 Pro". An emulator has none. */
  model: string | null;
  /** Such as "iOS 26.5" or "Android 16". */
  system: string;
  platform: "ios" | "android";
  isOn: boolean;
}

/**
 * What the page can show: the simulators and emulators, or what is missing before there can be any. `noXcode` means
 * that there is neither Xcode nor an Android SDK, and `problems` why one of the two is not listed.
 */
export type Found =
  | { kind: "devices"; devices: Device[]; problems: string[] }
  | { kind: "noXcode" }
  | { kind: "noNode" }
  | { kind: "noHub"; command: string };

export type Phase = "begin" | "move" | "end";

/** Only Android has `back`. */
export type Button = "home" | "app_switcher" | "lock" | "back";

export type Orientation = "portrait" | "landscape_left" | "portrait_upside_down" | "landscape_right";

export type Say =
  | { kind: "touch"; phase: Phase; x: number; y: number }
  | { kind: "button"; button: Button }
  | { kind: "key"; down: boolean; usage: number; key?: string; shifted?: boolean }
  | { kind: "turn"; orientation: Orientation }
  // Only for an emulator, which takes no `key`.
  | { kind: "text"; text: string }
  | { kind: "keycode"; down: boolean; keycode: number; meta?: number }
  | { kind: "refresh" };

/** What the page hears beside the pictures. Width and height are of the picture itself. */
export type Told =
  | { kind: "config"; width: number; height: number; orientation: Orientation; video: boolean }
  | { kind: "problem"; message: string }
  | { kind: "failed"; message: string };

/** A raw message is a JPEG, or with `video` a piece of H.264; anything else is what Rust tells about the screen. */
export type ScreenMessage = ArrayBuffer | Told;

export const deviceApi = {
  look: () => invoke<Found>("device_look"),
  start: (id: string) => invoke<void>("device_start", { id }),
  stop: (id: string) => invoke<void>("device_stop", { id }),
  /** Opens a URL, or starts the app with this bundle id. One of the two. */
  launch: (id: string, url?: string, bundleId?: string) => invoke<void>("device_launch", { id, url, bundleId }),
  /** Starts the live picture. Returns the number of the screen. */
  open: (id: string, onMessage: (message: ScreenMessage) => void) => {
    const events = new Channel<ScreenMessage>(onMessage);
    return invoke<number>("device_open", { id, events });
  },
  say: (screen: number, say: Say) => invoke<void>("device_say", { screen, say }),
  /** The page has drawn the last picture and can take another. */
  drawn: (screen: number) => invoke<void>("device_drawn", { screen }),
  close: (screen: number) => invoke<void>("device_close", { screen }),
};
