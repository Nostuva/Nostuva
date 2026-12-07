import type { Attachment } from "svelte/attachments";
import { layerStack, type LayerKind } from "$lib/utils/layerStack";

let size = $state(0);
layerStack.subscribe(next => (size = next));

export const layers = {
  get count() {
    return size;
  },
  dismissTop() {
    return layerStack.dismissTop();
  },
};

export function useLayer(
  kind: LayerKind,
  isOpen: () => boolean,
  close: () => void,
) {
  $effect(() => {
    if (!isOpen()) return;
    return layerStack.push(kind, close);
  });
}

export function layerWhileAttached(
  kind: LayerKind,
  close: () => void,
): Attachment {
  return () => layerStack.push(kind, close);
}
