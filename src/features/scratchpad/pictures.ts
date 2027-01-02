/** Pictures of the notes. They stand in the file of the notes, so a large one is made smaller first. */

/** More than the sidebar shows, and enough to read a screenshot when it is open large. */
const LONGEST_SIDE = 1800;
/** In bytes. Smaller ones stay as they are. */
const LARGE = 400_000;
const QUALITY = 0.88;
/** What every engine shows. Others, such as HEIC and TIFF, are written again as one of these. */
const KEPT_TYPES = ["image/png", "image/jpeg", "image/webp", "image/gif"];

export interface NotePicture {
  src: string;
  alt: string;
}

export async function readPicture(file: File): Promise<NotePicture> {
  // What is pasted is called "image.png", which says nothing.
  const alt = /^image\.\w+$/i.test(file.name) ? "" : file.name;
  try {
    return { src: await toAddress(await smaller(file)), alt };
  } catch (reason) {
    throw new Error(`Could not add “${file.name || "the picture"}”: ${(reason as Error).message}`);
  }
}

async function smaller(file: File): Promise<Blob> {
  // A GIF would lose its movement.
  if (file.type === "image/gif") return file;
  const picture = await createImageBitmap(file).catch((reason) => {
    console.error("Could not read the picture.", reason);
    throw new Error("it is damaged, or of a kind that the notes cannot show.");
  });
  try {
    const scale = Math.min(1, LONGEST_SIDE / Math.max(picture.width, picture.height));
    const isKept = KEPT_TYPES.includes(file.type);
    if (isKept && scale === 1 && file.size <= LARGE) return file;
    const canvas = document.createElement("canvas");
    canvas.width = Math.round(picture.width * scale);
    canvas.height = Math.round(picture.height * scale);
    const context = canvas.getContext("2d");
    if (!context) throw new Error("it could not be made smaller.");
    context.drawImage(picture, 0, 0, canvas.width, canvas.height);
    // JPEG has no clear parts. They would turn black.
    const type = hasClearParts(context) ? "image/png" : "image/jpeg";
    const made = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, type, QUALITY));
    if (!made) throw new Error("it could not be made smaller.");
    return isKept && made.size >= file.size ? file : made;
  } finally {
    picture.close();
  }
}

function hasClearParts(context: CanvasRenderingContext2D): boolean {
  const { data } = context.getImageData(0, 0, context.canvas.width, context.canvas.height);
  for (let i = 3; i < data.length; i += 4) if (data[i] < 255) return true;
  return false;
}

const toAddress = (blob: Blob) =>
  new Promise<string>((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result));
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(blob);
  });
