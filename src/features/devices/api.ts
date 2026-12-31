/** The typed edge to `src-tauri/src/devices/`. Keep in step with its commands. */
import { Channel, invoke } from "@tauri-apps/api/core";

export interface Device {
  id: string;
  name: string;
  /** Such as "iOS 26.5". */
  system: string;
  isOn: boolean;
}

/** What the page can show: the simulators, or what is missing before there can be any. */
export type Found =
  | { kind: "devices"; devices: Device[] }
  | { kind: "noXcode" }
  | { kind: "noNode" }
  | { kind: "noHub"; command: string };

export type Phase = "begin" | "move" | "end";

export type Button = "home" | "app_switcher" | "lock";

export type Orientation = "portrait" | "landscape_left" | "portrait_upside_down" | "landscape_right";

export type Say =
  | { kind: "touch"; phase: Phase; x: number; y: number }
  | { kind: "button"; button: Button }
  | { kind: "key"; down: boolean; usage: number }
  | { kind: "turn"; orientation: Orientation };

/** What the page hears beside the pictures. Width and height are of the picture itself. */
export type Told =
  { kind: "config"; width: number; height: number; orientation: Orientation } | { kind: "failed"; message: string };

/** A raw picture is a JPEG; anything else is what Rust tells about the screen. */
export type ScreenMessage = ArrayBuffer | Told;

export const deviceApi = {
  look: () => invoke<Found>("device_look"),
  start: (id: string) => invoke<void>("device_start", { id }),
  stop: (id: string) => invoke<void>("device_stop", { id }),
  /** Puts text on the clipboard of the simulator. The page then presses the keys that paste it. */
  copyIn: (id: string, text: string) => invoke<void>("device_copy_in", { id, text }),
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
