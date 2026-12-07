import type {
  Block,
  BlockMatch,
  CounterMeta,
  Memory,
  Space,
  SpaceDetail,
} from "$types";

declare global {
  const __NOSTUVA_COMMIT__: string;
  const __NOSTUVA_BUILD_LABEL__: string;
  interface Window {
    __NOSTUVA_DISABLE_VIEW_TRANSITIONS__?: boolean;
  }
  namespace App {
    interface PageData {
      /**
       * Card rows of a search or Space scope: a search's first results, a
       * Space's members; null when the page reads the plain library.
       */
      memories: Memory[] | null;
      /** Every result id of a search, in order; null when not searching. */
      memoryIds?: string[] | null;
      counterMeta?: CounterMeta;
      searchBlocks: Block[];
      blockMatches: BlockMatch[];
      memory?: Memory;
      allTags?: string[];
      spaces?: Space[];
      space?: SpaceDetail;
    }
  }
}
