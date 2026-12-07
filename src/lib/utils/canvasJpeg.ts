const JPEG_QUALITY = 0.82;
const JPEG_DATA_URL_PREFIX = "data:image/jpeg;base64,";

export function canvasToJpegBase64(canvas: HTMLCanvasElement): string {
  const dataUrl = canvas.toDataURL("image/jpeg", JPEG_QUALITY);
  if (!dataUrl.startsWith(JPEG_DATA_URL_PREFIX)) {
    throw new Error("Canvas has no JPEG");
  }
  return dataUrl.slice(JPEG_DATA_URL_PREFIX.length);
}
