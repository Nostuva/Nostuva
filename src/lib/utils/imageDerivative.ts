import { type } from "@tauri-apps/plugin-os";
import type { Attachment } from "$lib/types";
import { attachmentUrl } from "./attachmentUrl";

export type DerivativeFit = "cover" | "contain";

/** Requested boxes are rounded up to this many device pixels, so a resize asks again rarely. */
export const DERIVATIVE_STEP = 200;
/** No copy is made of a picture whose long edge is under this (smallest copy 400 px plus 10 %). */
export const SMALLEST_DERIVED_EDGE = 440;

const DERIVABLE = new Set([
  "image/jpeg",
  "image/png",
  "image/webp",
  "image/bmp",
  "image/tiff",
  "image/heic",
  "image/heif",
  "image/avif",
]);

/** Display-sized copies are used on the desktop; phones keep the thumbnail and the original. */
export function derivativesEnabled(): boolean {
  try {
    const os = type();
    return os === "macos" || os === "linux" || os === "windows";
  } catch {
    return false;
  }
}

export function roundUpToStep(devicePixels: number): number {
  if (!(devicePixels > 0)) return 0;
  return Math.ceil(devicePixels / DERIVATIVE_STEP) * DERIVATIVE_STEP;
}

/**
 * The URL of the smallest stored copy that fills `width` x `height` device pixels. Rust answers
 * with the original when no copy is large enough or the picture cannot have copies.
 */
export function derivativeUrl(
  id: string,
  fit: DerivativeFit,
  width: number,
  height: number,
): string {
  return `${attachmentUrl(id)}?fit=${fit}&w=${roundUpToStep(width)}&h=${roundUpToStep(height)}`;
}

export function hasDerivatives(
  attachment:
    | Pick<Attachment, "mime_type" | "width" | "height" | "held_by">
    | null
    | undefined,
  insideProtectedScope: boolean,
): boolean {
  if (!attachment || insideProtectedScope || attachment.held_by?.length)
    return false;
  if (!DERIVABLE.has(attachment.mime_type) || !derivativesEnabled())
    return false;
  const long = Math.max(attachment.width ?? 0, attachment.height ?? 0);
  return !long || long > SMALLEST_DERIVED_EDGE;
}

export function devicePixels(cssPixels: number): number {
  return cssPixels * (globalThis.devicePixelRatio || 1);
}

const PLAIN_ATTACHMENT =
  /^(?:attachment:\/\/(?:localhost\/)?|http:\/\/attachment\.localhost\/)([0-9a-fA-F]+)$/;

/** The attachment id of a note image `src` that names a stored file with no query. */
export function noteImageAttachmentId(src: string): string | null {
  return src.match(PLAIN_ATTACHMENT)?.[1] ?? null;
}

/** A note image drawn `cssWidth` wide: its copy where there is one, else its source. */
export function noteImageDisplaySrc(
  id: string,
  cssWidth: number,
): string | null {
  if (!derivativesEnabled() || !(cssWidth > 0)) return null;
  return derivativeUrl(id, "cover", devicePixels(cssWidth), 0);
}
