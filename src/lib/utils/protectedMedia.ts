const objectUrls = new Set<string>();
const wipeListeners = new Set<(spaceId?: string) => void>();

let wipes = 0;

export function onProtectedWipe(
  listener: (spaceId?: string) => void,
): () => void {
  wipeListeners.add(listener);
  return () => {
    wipeListeners.delete(listener);
  };
}

export function protectedWipeCount(): number {
  return wipes;
}

export const PROTECTED_MEDIA_ATTRIBUTE = "data-protected-media";
export const PROTECTED_GRID_ATTRIBUTE = "data-protected-grid";

export function trackProtectedObjectUrl(url: string): string {
  objectUrls.add(url);
  return url;
}

export function releaseProtectedObjectUrl(url: string): void {
  URL.revokeObjectURL(url);
  objectUrls.delete(url);
}

export function wipeProtectedMedia(spaceId?: string): void {
  wipes += 1;
  for (const url of objectUrls) URL.revokeObjectURL(url);
  objectUrls.clear();
  for (const listener of wipeListeners) listener(spaceId);
  if (typeof document === "undefined") return;
  for (const element of document.querySelectorAll<HTMLMediaElement>(
    `[${PROTECTED_MEDIA_ATTRIBUTE}], [${PROTECTED_GRID_ATTRIBUTE}] :is(img, video, audio)`,
  )) {
    element.removeAttribute("src");
    if (element instanceof HTMLMediaElement) element.load();
  }
}
