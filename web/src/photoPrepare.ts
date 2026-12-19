// Prepares a photo on the phone before sending it: smaller JPEG, thumbnail, date taken.
// Drawing on a canvas drops every hidden detail of the original, GPS position included.

const MAX_SIDE = 2048;
const THUMB_SHORT_SIDE = 360;
const QUALITY = 0.82;

export interface PreparedPhoto {
  image: Blob;
  thumb: Blob;
  takenAt: string | null;
}

export async function preparePhoto(file: File): Promise<PreparedPhoto> {
  const takenAt = await readTakenAt(file).catch(() => null);
  const url = URL.createObjectURL(file);
  try {
    // An <img> decodes whatever the phone can show (HEIC included) and applies the rotation.
    const img = new Image();
    img.src = url;
    await img.decode();
    const { naturalWidth: w, naturalHeight: ht } = img;
    const scale = Math.min(1, MAX_SIDE / Math.max(w, ht));
    const large = draw(img, w * scale, ht * scale);
    const image = await toJpeg(large);
    const thumbScale = Math.min(1, THUMB_SHORT_SIDE / Math.min(large.width, large.height));
    const small = draw(
      large,
      Math.min(large.width * thumbScale, MAX_SIDE),
      Math.min(large.height * thumbScale, MAX_SIDE),
    );
    const thumb = await toJpeg(small);
    // iOS keeps canvas memory until the size is reset.
    for (const canvas of [large, small]) canvas.width = canvas.height = 0;
    return { image, thumb, takenAt };
  } finally {
    URL.revokeObjectURL(url);
  }
}

function draw(source: CanvasImageSource, width: number, height: number): HTMLCanvasElement {
  const canvas = document.createElement("canvas");
  canvas.width = Math.max(1, Math.round(width));
  canvas.height = Math.max(1, Math.round(height));
  const context = canvas.getContext("2d");
  if (!context) throw new Error("canvas unavailable");
  context.fillStyle = "#fff"; // transparent images
  context.fillRect(0, 0, canvas.width, canvas.height);
  context.imageSmoothingQuality = "high";
  context.drawImage(source, 0, 0, canvas.width, canvas.height);
  return canvas;
}

function toJpeg(canvas: HTMLCanvasElement): Promise<Blob> {
  return new Promise((resolve, reject) => {
    canvas.toBlob(
      (blob) => (blob?.type === "image/jpeg" ? resolve(blob) : reject(new Error("JPEG encoding failed"))),
      "image/jpeg",
      QUALITY,
    );
  });
}

// --- EXIF: only the date taken and its time offset ---

async function readTakenAt(file: File): Promise<string | null> {
  const bytes = new Uint8Array(await file.slice(0, 1024 * 1024).arrayBuffer());
  // "Exif\0\0" comes before the TIFF block, in JPEG as in HEIC files.
  for (let i = 0; i + 14 < bytes.length; i++) {
    if (
      bytes[i] === 0x45 &&
      bytes[i + 1] === 0x78 &&
      bytes[i + 2] === 0x69 &&
      bytes[i + 3] === 0x66 &&
      bytes[i + 4] === 0 &&
      bytes[i + 5] === 0
    ) {
      const date = parseTiff(new DataView(bytes.buffer, i + 6));
      if (date) return date;
    }
  }
  return null;
}

/** -> "2025-07-20T18:30:00+02:00", or without offset when the photo does not have it. */
export function parseTiff(view: DataView): string | null {
  const order = view.getUint16(0);
  if (order !== 0x4949 && order !== 0x4d4d) return null;
  const little = order === 0x4949;

  const entries = (offset: number): Map<number, number> => {
    const found = new Map<number, number>();
    const count = view.getUint16(offset, little);
    for (let n = 0; n < count; n++) {
      const entry = offset + 2 + n * 12;
      found.set(view.getUint16(entry, little), entry);
    }
    return found;
  };
  const text = (entry: number | undefined): string => {
    if (entry === undefined) return "";
    const length = view.getUint32(entry + 4, little);
    const start = length > 4 ? view.getUint32(entry + 8, little) : entry + 8;
    let value = "";
    for (let n = 0; n < Math.min(length, 32); n++) {
      const code = view.getUint8(start + n);
      if (code === 0) break;
      value += String.fromCharCode(code);
    }
    return value;
  };

  const exifPointer = entries(view.getUint32(4, little)).get(0x8769);
  if (exifPointer === undefined) return null;
  const exif = entries(view.getUint32(exifPointer + 8, little));
  const date = /^(\d{4}):(\d\d):(\d\d) (\d\d:\d\d:\d\d)/.exec(text(exif.get(0x9003)));
  if (!date || date[1] === "0000") return null;
  const offset = /^[+-]\d\d:\d\d$/.exec(text(exif.get(0x9011)))?.[0] ?? "";
  return `${date[1]}-${date[2]}-${date[3]}T${date[4]}${offset}`;
}
