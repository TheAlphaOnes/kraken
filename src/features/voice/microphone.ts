import { isMac } from "../../lib/platform";
import { RATE } from "./cutter";
// A file of its own, because the security policy of the app refuses a data address here.
import worklet from "./microphone-worklet.js?url&no-inline";

export interface Microphone {
  close: () => void;
}

/** Why there is no sound, in words that help. */
function problemOf(reason: unknown): Error {
  const name = reason instanceof DOMException ? reason.name : "";
  if (name === "NotAllowedError")
    return new Error(
      isMac
        ? "KrakenCode may not use the microphone. Allow it in System Settings, under Privacy & Security, Microphone."
        : "KrakenCode may not use the microphone. Allow it in the settings of your system.",
    );
  if (name === "NotFoundError") return new Error("There is no microphone. Connect one and try again.");
  if (name === "NotReadableError") return new Error("The microphone does not answer. Another app may be using it.");
  return new Error(`The microphone could not be opened. ${reason instanceof Error ? reason.message : String(reason)}`);
}

/** `heard` gets 100 ms of sound at a time, `lost` is called when the microphone goes away. */
export async function openMicrophone(heard: (samples: Float32Array) => void, lost: () => void): Promise<Microphone> {
  if (!navigator.mediaDevices?.getUserMedia) throw new Error("The web engine of this system cannot record sound.");
  const stream = await navigator.mediaDevices
    .getUserMedia({ audio: { channelCount: 1, echoCancellation: true, noiseSuppression: true, autoGainControl: true } })
    .catch((reason) => Promise.reject(problemOf(reason)));
  let context: AudioContext | undefined;
  const close = () => {
    for (const track of stream.getTracks()) track.stop();
    void context?.close();
    context = undefined;
  };
  try {
    context = new AudioContext({ sampleRate: RATE });
    await context.audioWorklet.addModule(worklet);
    const node = new AudioWorkletNode(context, "microphone", { numberOfOutputs: 0 });
    node.port.onmessage = ({ data }) => context && heard(data as Float32Array);
    context.createMediaStreamSource(stream).connect(node);
    await context.resume();
  } catch (reason) {
    close();
    throw problemOf(reason);
  }
  stream.getAudioTracks()[0]?.addEventListener("ended", lost);
  return { close };
}
