import { untrack, type Snippet } from "svelte";

export const readerInfo = $state<{
  section: Snippet | null;
  owner: symbol | null;
  memoryId: string | null;
  pages: (() => number) | null;
}>({ section: null, owner: null, memoryId: null, pages: null });

export function claimReaderInfo(
  owner: symbol,
  section: Snippet,
  memoryId: string,
  pages: () => number,
): () => void {
  untrack(() => {
    readerInfo.section = section;
    readerInfo.owner = owner;
    readerInfo.memoryId = memoryId;
    readerInfo.pages = pages;
  });
  return () =>
    untrack(() => {
      if (readerInfo.owner !== owner) return;
      readerInfo.section = null;
      readerInfo.owner = null;
      readerInfo.memoryId = null;
      readerInfo.pages = null;
    });
}
