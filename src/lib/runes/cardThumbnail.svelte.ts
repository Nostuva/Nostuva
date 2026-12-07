import type { Attachment } from "svelte/attachments";
import type { MemoryAttachment } from "$lib/types";
import { attachmentUrl } from "$lib/utils/attachmentUrl";
import { cardThumbnails } from "$lib/utils/cardThumbnails";
import { pdfThumbnailWidth } from "$lib/utils/thumbnailSize";
import type { ThumbnailJob, ThumbnailKind } from "$lib/utils/thumbnailLoader";
import { createProtectedPoster } from "./protectedPoster.svelte";
import { getProtectedScope } from "./protectedScope";

const NEAR_VIEWPORT = "600px 0px";

export interface ThumbnailSource {
  id?: string;
  kind?: ThumbnailKind;
}

export function createCardThumbnail(source: () => ThumbnailSource) {
  const insideProtected = !!getProtectedScope();
  let url = $state<string>();
  let missing = $state(false);

  const attach: Attachment<HTMLElement> = host => {
    const { id, kind } = source();
    if (!id || !kind) return;
    const card = host.firstElementChild ?? host;
    let job: ThumbnailJob | undefined;
    let alive = true;

    const begin = () => {
      if (job || url || insideProtected) return;
      const request = cardThumbnails.request(id, kind, () =>
        pdfThumbnailWidth(card.clientWidth, window.devicePixelRatio || 1),
      );
      job = request;
      request.url.then(resolved => {
        if (!alive) return;
        if (resolved) url = resolved;
        else missing = true;
      });
    };

    const observer = new IntersectionObserver(
      ([entry]) => {
        if (entry.isIntersecting) begin();
        else {
          job?.cancel();
          job = undefined;
        }
      },
      { rootMargin: NEAR_VIEWPORT },
    );
    observer.observe(card);

    return () => {
      alive = false;
      observer.disconnect();
      job?.cancel();
    };
  };

  return {
    get url() {
      return url;
    },
    get missing() {
      return missing;
    },
    attach,
  };
}

export interface PosterSubject {
  memoryId: string;
  attachment?: MemoryAttachment;
  kind?: ThumbnailKind;
}

export interface CardPoster {
  readonly url: string | undefined;
  readonly missing: boolean;
  attach: Attachment<HTMLElement>;
}

export function createCardPoster(subject: () => PosterSubject): CardPoster {
  const scope = getProtectedScope();
  if (!scope) {
    return createCardThumbnail(() => {
      const { attachment, kind } = subject();
      return { id: attachment?.id, kind };
    });
  }

  const sealed = createProtectedPoster(() => ({
    spaceId: scope.spaceId,
    epoch: scope.epoch,
    memoryId: subject().memoryId,
    attachment: subject().attachment,
  }));

  return {
    get url() {
      const posterId =
        subject().attachment?.thumbnail_id ?? sealed.generatedId ?? undefined;
      return posterId ? attachmentUrl(posterId) : undefined;
    },
    get missing() {
      return sealed.failed;
    },
    attach: host =>
      sealed.attach((host.firstElementChild as HTMLElement | null) ?? host),
  };
}
