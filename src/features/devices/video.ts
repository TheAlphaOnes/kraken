/** The video of an Android emulator: H.264 in pieces from the hub, decoded and drawn to a canvas. */

export interface VideoWatcher {
  /** A new picture is on the canvas. */
  drew: (width: number, height: number) => void;
  /** It cannot go on without a whole picture. */
  resync: () => void;
  failed: (message: string) => void;
}

export interface Video {
  canvas: HTMLCanvasElement;
  /** A piece as Rust sends it: a byte that is 1 for a whole picture, and H.264 in Annex-B. */
  feed: (message: ArrayBuffer) => void;
  /** The picture on the canvas, as a JPEG. */
  jpeg: () => Promise<ArrayBuffer>;
  close: () => void;
}

/** More pieces than this waiting means that decoding does not keep up. */
const DECODE_QUEUE = 8;

/** The SPS of a whole picture, which says what the decoder is made for. */
function spsOf(data: Uint8Array): { codec: string; bytes: string } | null {
  for (let i = 0; i + 6 < data.length; i++) {
    if (data[i] !== 0 || data[i + 1] !== 0 || data[i + 2] !== 1 || (data[i + 3] & 0x1f) !== 7) continue;
    let end = i + 4;
    while (end + 2 < data.length && !(data[end] === 0 && data[end + 1] === 0 && data[end + 2] <= 1)) end++;
    if (end + 2 >= data.length) end = data.length;
    const codec = [...data.subarray(i + 4, i + 7)].map((byte) => byte.toString(16).padStart(2, "0")).join("");
    return { codec: `avc1.${codec}`, bytes: data.subarray(i + 4, end).join() };
  }
  return null;
}

export function openVideo(watcher: VideoWatcher): Video {
  if (typeof VideoDecoder === "undefined") {
    throw new Error("The web view of this system cannot decode video, which Android emulators need. Update macOS.");
  }
  const canvas = document.createElement("canvas");
  const context = canvas.getContext("2d");
  if (!context) throw new Error("This computer cannot draw the screen of the emulator.");

  let decoder: VideoDecoder | null = null;
  let configured = "";
  let awaitsKey = true;
  let errors = 0;
  let count = 0;
  let hasPicture = false;
  let isClosed = false;

  function drop() {
    if (decoder && decoder.state !== "closed") decoder.close();
    decoder = null;
    configured = "";
    awaitsKey = true;
  }

  /** The first error may be one bad piece, so a whole picture is asked for. A second one says so. */
  function broke(reason: unknown) {
    drop();
    if (isClosed) return;
    if (++errors === 1) watcher.resync();
    else watcher.failed(`The video of the emulator could not be decoded. ${String(reason)}`);
  }

  function draw(frame: VideoFrame) {
    try {
      if (isClosed) return;
      const { displayWidth: width, displayHeight: height } = frame;
      // Setting the size also clears the canvas, so only when it changes.
      if (canvas.width !== width || canvas.height !== height) {
        canvas.width = width;
        canvas.height = height;
      }
      context!.drawImage(frame, 0, 0, width, height);
      hasPicture = true;
      watcher.drew(width, height);
    } finally {
      frame.close();
    }
  }

  return {
    canvas,
    feed(message) {
      if (isClosed) return;
      const bytes = new Uint8Array(message);
      const isKey = bytes[0] === 1;
      const data = bytes.subarray(1);
      if (awaitsKey && !isKey) return;
      // What waits would only be later and later, so it goes and a whole picture begins again.
      if (decoder && decoder.decodeQueueSize > DECODE_QUEUE && !isKey) {
        drop();
        watcher.resync();
        return;
      }
      try {
        const sps = isKey ? spsOf(data) : null;
        // A new size, as after a turn, gets a decoder of its own.
        if (sps && sps.bytes !== configured) {
          drop();
          decoder = new VideoDecoder({ output: draw, error: broke });
          decoder.configure({ codec: sps.codec, optimizeForLatency: true });
          configured = sps.bytes;
        }
        if (!decoder) return;
        awaitsKey = false;
        // Only the order of the times matters, as each picture is drawn as it comes.
        decoder.decode(new EncodedVideoChunk({ type: isKey ? "key" : "delta", timestamp: count++, data }));
      } catch (reason) {
        broke(reason);
      }
    },
    async jpeg() {
      if (!hasPicture) throw new Error("The simulator has no picture yet.");
      const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, "image/jpeg", 0.9));
      if (!blob) throw new Error("The picture of the simulator could not be made.");
      return blob.arrayBuffer();
    },
    close() {
      isClosed = true;
      drop();
    },
  };
}
