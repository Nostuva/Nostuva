import { readText, readImage } from "@tauri-apps/plugin-clipboard-manager";

export async function rgbaToFile(
  rgba: Uint8Array,
  width: number,
  height: number,
): Promise<File> {
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;

  const ctx = canvas.getContext("2d");
  if (!ctx) {
    throw new Error("Failed to get canvas 2d context");
  }

  const imageData = new ImageData(new Uint8ClampedArray(rgba), width, height);
  ctx.putImageData(imageData, 0, 0);

  const blob = await new Promise<Blob | null>(resolve =>
    canvas.toBlob(resolve, "image/png"),
  );

  if (!blob) {
    throw new Error("Failed to convert canvas to PNG blob");
  }

  const timestamp = Date.now();
  return new File([blob], `clipboard-${timestamp}.png`, { type: "image/png" });
}

export interface ClipboardContent {
  files: File[];
  paths: string[];
}

export function fileUrlToPath(fileUrl: string): string {
  const pathname = decodeURIComponent(new URL(fileUrl.trim()).pathname);
  return /^\/[A-Za-z]:/.test(pathname) ? pathname.slice(1) : pathname;
}

export function pathBasename(filePath: string): string {
  return filePath.split(/[\\/]/).pop() || "file";
}

async function readClipboardImageFile(): Promise<File | null> {
  try {
    const clipboardImage = await readImage();
    const rgba = await clipboardImage.rgba();
    const size = await clipboardImage.size();
    return await rgbaToFile(rgba, size.width, size.height);
  } catch {
    return null;
  }
}

export async function readClipboardContent(): Promise<ClipboardContent> {
  const image = await readClipboardImageFile();
  if (image) return { files: [image], paths: [] };

  try {
    const trimmed = (await readText())?.trim();
    if (trimmed?.startsWith("file://")) {
      return { files: [], paths: [fileUrlToPath(trimmed)] };
    }
    if (trimmed?.startsWith("/")) {
      return { files: [], paths: [trimmed] };
    }
  } catch (error) {
    console.error("Failed to read clipboard text:", error);
  }

  return { files: [], paths: [] };
}
