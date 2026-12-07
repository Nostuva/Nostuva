import type { Attachment } from "svelte/attachments";
import type { MemoryAttachment } from "$lib/types";
import { pdfThumbnailWidth } from "$lib/utils/thumbnailSize";
import {
  posterKindOf,
  protectedPosters,
  type PosterJob,
} from "$lib/utils/protectedPosters";

const NEAR_VIEWPORT = "600px 0px";

export interface PosterSource {
  spaceId: string;
  epoch: number;
  memoryId: string;
  attachment?: MemoryAttachment;
}

export function createProtectedPoster(source: () => PosterSource) {
  let generatedId = $state<string>();
  let failed = $state(false);

  const attach: Attachment<HTMLElement> = host => {
    const { spaceId, epoch, memoryId, attachment } = source();
    if (!attachment || attachment.thumbnail_id) return;
    if (!posterKindOf(attachment.mime_type)) return;
    let request: ReturnType<typeof protectedPosters.request> | undefined;
    let alive = true;

    const job: PosterJob = {
      spaceId,
      epoch,
      memoryId,
      attachment,
      width: () =>
        pdfThumbnailWidth(host.clientWidth, window.devicePixelRatio || 1),
    };

    const begin = () => {
      if (request || generatedId) return;
      const started = protectedPosters.request(job);
      request = started;
      started.posterId.then(posterId => {
        if (!alive) return;
        if (posterId) generatedId = posterId;
        else failed = true;
      });
    };

    const observer = new IntersectionObserver(
      ([entry]) => {
        if (entry.isIntersecting) begin();
        else {
          request?.cancel();
          request = undefined;
        }
      },
      { rootMargin: NEAR_VIEWPORT },
    );
    observer.observe(host);

    return () => {
      alive = false;
      observer.disconnect();
      request?.cancel();
    };
  };

  return {
    get generatedId() {
      return generatedId;
    },
    get failed() {
      return failed;
    },
    attach,
  };
}
