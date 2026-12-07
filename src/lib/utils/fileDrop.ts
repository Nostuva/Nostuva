import { getCurrentWebview } from "@tauri-apps/api/webview";
import { error as logError } from "@tauri-apps/plugin-log";

export interface DropPoint {
  x: number;
  y: number;
}

export interface FileDropHandler {
  target?: () => Element | null;
  onHover: (active: boolean) => void;
  onDrop: (paths: string[], point: DropPoint) => void;
}

const handlers: FileDropHandler[] = [];
const dragObservers = new Set<(active: boolean) => void>();
let listening = false;
let hovered: FileDropHandler | undefined;
let refusedDrop: (() => void) | undefined;

export function refusePendingFileDrop(onRefused: () => void) {
  refusedDrop = onRefused;
  setHovered(undefined);
  announceDrag(false);
}

function acceptNewDropIntent(event: PointerEvent) {
  if (event.isTrusted) refusedDrop = undefined;
}

function handlerAt(position: {
  x: number;
  y: number;
}): FileDropHandler | undefined {
  const x = position.x / window.devicePixelRatio;
  const y = position.y / window.devicePixelRatio;
  const targeted = handlers.findLast(handler => {
    const rect = handler.target?.()?.getBoundingClientRect();
    return (
      rect !== undefined &&
      x >= rect.left &&
      x <= rect.right &&
      y >= rect.top &&
      y <= rect.bottom
    );
  });
  return targeted ?? handlers.findLast(handler => !handler.target);
}

function announceDrag(active: boolean) {
  for (const observer of dragObservers) observer(active);
}

function setHovered(next: FileDropHandler | undefined) {
  if (next === hovered) return;
  hovered?.onHover(false);
  next?.onHover(true);
  hovered = next;
}

async function startListening() {
  if (listening) return;
  listening = true;
  window.addEventListener("pointerdown", acceptNewDropIntent, true);
  try {
    await getCurrentWebview().onDragDropEvent(event => {
      const payload = event.payload;
      if (refusedDrop) {
        if (payload.type === "drop") {
          const onRefused = refusedDrop;
          refusedDrop = undefined;
          if (payload.paths.length > 0) onRefused();
        }
        return;
      }
      if (payload.type === "leave") {
        setHovered(undefined);
        announceDrag(false);
      } else if (payload.type === "drop") {
        const handler = handlerAt(payload.position);
        setHovered(undefined);
        announceDrag(false);
        if (payload.paths.length > 0) {
          handler?.onDrop(payload.paths, {
            x: payload.position.x / window.devicePixelRatio,
            y: payload.position.y / window.devicePixelRatio,
          });
        }
      } else {
        setHovered(handlerAt(payload.position));
        announceDrag(true);
      }
    });
  } catch (error) {
    listening = false;
    window.removeEventListener("pointerdown", acceptNewDropIntent, true);
    void logError(`Failed to listen for file drops: ${String(error)}`);
  }
}

export function registerFileDropHandler(handler: FileDropHandler): () => void {
  handlers.push(handler);
  void startListening();
  return () => {
    if (hovered === handler) hovered = undefined;
    const index = handlers.indexOf(handler);
    if (index >= 0) handlers.splice(index, 1);
  };
}

export function observeFileDrag(
  observer: (active: boolean) => void,
): () => void {
  dragObservers.add(observer);
  void startListening();
  return () => dragObservers.delete(observer);
}
