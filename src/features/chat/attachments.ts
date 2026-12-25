import { markRaw } from "vue";
import { readDroppedPicture } from "../../lib/file-drop";
import type { Attachment } from "./conversation";

/** The kinds that every agent can see. */
const PICTURE = /^image\/(png|jpeg|gif|webp)$/;
/** In bytes or characters, which are close enough. */
const LONGEST_FILE = 200_000;

export type AttachmentContent =
  | { type: "text"; text: string }
  /** `data` is base64. */
  | { type: "image"; mediaType: string; data: string };

export function attachmentFromFile(file: File): Attachment {
  return {
    id: crypto.randomUUID(),
    name: file.name || "Pasted file",
    file: markRaw(file), // A proxy of a file cannot be read.
    previewUrl: PICTURE.test(file.type) ? URL.createObjectURL(file) : undefined,
  };
}

export async function attachmentFromPath(path: string): Promise<Attachment> {
  try {
    const picture = await readDroppedPicture(path);
    if (picture) return { ...attachmentFromFile(picture), path };
  } catch (reason) {
    // The agent can still open it by its path.
    console.error("Could not read the picture.", reason);
  }
  return byPath(path);
}

export const attachmentFromFolder = (path: string): Attachment => ({ ...byPath(path), isFolder: true });

const byPath = (path: string): Attachment => ({
  id: crypto.randomUUID(),
  name: path.split(/[\\/]/).filter(Boolean).pop() ?? path,
  path,
});

/** Frees the memory behind a thumbnail that is no longer shown. */
export function releasePreview({ previewUrl }: Attachment): void {
  if (previewUrl) URL.revokeObjectURL(previewUrl);
}

/** The content of a picked or pasted file. */
export async function readAttachment({ name, file }: Attachment): Promise<AttachmentContent> {
  if (!file) throw new Error(`“${name}” could not be read. Attach it again.`);
  if (PICTURE.test(file.type)) return { type: "image", mediaType: file.type, data: await toBase64(file) };
  return { type: "text", text: asText(name, await readText(name, file)) };
}

/** Why no agent could get this file. Null when it can. */
export async function problemWith(file: File): Promise<string | null> {
  if (PICTURE.test(file.type)) return null;
  return readText(file.name || "Pasted file", file).then(
    () => null,
    (reason: Error) => reason.message,
  );
}

/** A dropped file has a path, and one that was picked has none. */
const DROP_IT = "Drop it on the chat, and the agent opens it by itself.";

async function readText(name: string, file: File): Promise<string> {
  if (file.size > LONGEST_FILE) throw new Error(`“${name}” is larger than 200 KB. ${DROP_IT}`);
  const text = await file.text();
  if (text.includes("\0")) throw new Error(`“${name}” is not a text file or an image. ${DROP_IT}`);
  return text;
}

function asText(name: string, text: string): string {
  return `File ${name}:\n\n${text}`;
}

export function toBase64(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result).split(",")[1] ?? "");
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(file);
  });
}
