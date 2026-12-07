import { SvelteSet } from "svelte/reactivity";

const broken = new SvelteSet<string>();

export function isFieldThumbnailBroken(attachmentId: string): boolean {
  return broken.has(attachmentId);
}

export function markFieldThumbnailBroken(attachmentId: string) {
  broken.add(attachmentId);
}
