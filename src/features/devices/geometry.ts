/** Where the places of the screen are, for the page and its agents. */

import type { Orientation } from "./api";

export interface ScreenConfig {
  width: number;
  height: number;
  orientation: Orientation;
  /** The pictures are upright as they come, however the screen is turned. */
  video?: boolean;
}

export interface Geometry {
  /** Of the picture as it is shown, upright. */
  width: number;
  height: number;
  /** How the picture turns to stand upright, in degrees clockwise. */
  rotation: number;
  /** What a touch must be turned by before the hub takes it. */
  inputOrientation: Orientation | undefined;
}

export const ROTATION: Record<Orientation, number> = {
  portrait: 0,
  landscape_left: 90,
  landscape_right: -90,
  portrait_upside_down: 180,
};

export const ORIENTATIONS: Orientation[] = ["portrait", "landscape_left", "landscape_right", "portrait_upside_down"];

/** The hub sends pictures in the frame of the device, which may be turned from the screen. */
export function geometryOf(current: ScreenConfig): Geometry {
  if (current.video) {
    return { width: current.width, height: current.height, rotation: 0, inputOrientation: undefined };
  }
  const degrees = ROTATION[current.orientation];
  const sideways = Math.abs(degrees) === 90;
  const rawLandscape = current.width > current.height;
  // Upright frames that come sideways need no turn, and no turn of the touch.
  const needsRotation = degrees === 180 || (sideways && !rawLandscape);
  return {
    width: sideways ? Math.max(current.width, current.height) : Math.min(current.width, current.height),
    height: sideways ? Math.min(current.width, current.height) : Math.max(current.width, current.height),
    rotation: needsRotation ? degrees : 0,
    inputOrientation: needsRotation ? current.orientation : undefined,
  };
}

export const clamp01 = (value: number) => Math.min(1, Math.max(0, value));

/** A place on the upright picture, as the frame of the hub holds it. Both from 0 to 1. */
export function hubPoint(x: number, y: number, orientation: Orientation | undefined): { x: number; y: number } {
  switch (orientation) {
    case "landscape_left":
      return { x: y, y: 1 - x };
    case "landscape_right":
      return { x: 1 - y, y: x };
    case "portrait_upside_down":
      return { x: 1 - x, y: 1 - y };
    default:
      return { x, y };
  }
}

/** Pixels of the upright picture, as the hub holds them. */
export function hubPointOfPixels(x: number, y: number, geometry: Geometry): { x: number; y: number } {
  const { width, height, inputOrientation } = geometry;
  if (x < 0 || y < 0 || x > width || y > height) {
    throw new Error(`(${x}, ${y}) is outside the picture, which is ${width}×${height} pixels.`);
  }
  return hubPoint(x / width, y / height, inputOrientation);
}

/** The size of a JPEG, from its start. Null when it is not one. */
export function jpegSize(bytes: ArrayBuffer): { width: number; height: number } | null {
  const view = new DataView(bytes);
  if (view.byteLength < 4 || view.getUint16(0) !== 0xffd8) return null;
  let offset = 2;
  while (offset + 4 <= view.byteLength) {
    if (view.getUint8(offset) !== 0xff) {
      offset++;
      continue;
    }
    const marker = view.getUint8(offset + 1);
    if (marker === 0xd8 || marker === 0x01 || (marker >= 0xd0 && marker <= 0xd7)) {
      offset += 2;
      continue;
    }
    if (marker === 0xd9 || marker === 0xda) return null;
    const length = view.getUint16(offset + 2);
    if (length < 2) return null;
    const isFrame = (marker >= 0xc0 && marker <= 0xc3) || (marker >= 0xc5 && marker <= 0xc7) || (marker >= 0xc9 && marker <= 0xcb) || (marker >= 0xcd && marker <= 0xcf);
    if (isFrame) {
      if (offset + 9 > view.byteLength) return null;
      return { height: view.getUint16(offset + 5), width: view.getUint16(offset + 7) };
    }
    offset += 2 + length;
  }
  return null;
}

/** The picture turned upright, for an agent to look at. */
export async function uprightJpeg(bytes: ArrayBuffer, geometry: Geometry): Promise<ArrayBuffer> {
  if (geometry.rotation === 0) return bytes;
  const bitmap = await createImageBitmap(new Blob([bytes], { type: "image/jpeg" }));
  const canvas = document.createElement("canvas");
  canvas.width = geometry.width;
  canvas.height = geometry.height;
  const context = canvas.getContext("2d");
  if (!context) {
    bitmap.close();
    throw new Error("This computer cannot make a picture of the simulator.");
  }
  context.translate(geometry.width / 2, geometry.height / 2);
  context.rotate((geometry.rotation * Math.PI) / 180);
  const sideways = Math.abs(geometry.rotation) === 90;
  const drawWidth = sideways ? geometry.height : geometry.width;
  const drawHeight = sideways ? geometry.width : geometry.height;
  context.drawImage(bitmap, -drawWidth / 2, -drawHeight / 2, drawWidth, drawHeight);
  bitmap.close();
  const blob = await new Promise<Blob>((resolve, reject) =>
    canvas.toBlob(
      (made) => (made ? resolve(made) : reject(new Error("The picture of the simulator could not be made."))),
      "image/jpeg",
      0.9,
    ),
  );
  return blob.arrayBuffer();
}

/** The mean difference of the colors, of 255, below which two pictures count as the same one. */
const SAME = 2;

/** Whether two pictures show the same, apart from small things such as a clock. */
export async function looksAlike(first: ArrayBuffer, second: ArrayBuffer): Promise<boolean> {
  const canvas = document.createElement("canvas");
  canvas.width = 32;
  canvas.height = 64;
  const context = canvas.getContext("2d", { willReadFrequently: true });
  if (!context) return false; // Then nothing is claimed about them.
  const pixels = async (bytes: ArrayBuffer) => {
    const bitmap = await createImageBitmap(new Blob([bytes], { type: "image/jpeg" }));
    context.drawImage(bitmap, 0, 0, canvas.width, canvas.height);
    bitmap.close();
    return context.getImageData(0, 0, canvas.width, canvas.height).data;
  };
  const before = await pixels(first);
  const after = await pixels(second);
  let sum = 0;
  for (let i = 0; i < before.length; i++) sum += Math.abs(before[i] - after[i]);
  return sum / before.length < SAME;
}

/** Base64 of a picture, for MCP. */
export function base64Of(bytes: ArrayBuffer): string {
  const view = new Uint8Array(bytes);
  let binary = "";
  const step = 0x2000;
  for (let i = 0; i < view.length; i += step) binary += String.fromCharCode(...view.subarray(i, i + step));
  return btoa(binary);
}
