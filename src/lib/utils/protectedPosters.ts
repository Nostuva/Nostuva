import { info, warn } from "@tauri-apps/plugin-log";
import { sessionSetPoster } from "$lib/commands/protectedSpaces";
import type { MemoryAttachment } from "$lib/types";
import { attachmentUrl } from "./attachmentUrl";
import { renderPdfFirstPage } from "./pdfFirstPage";
import { createPosterQueue } from "./posterQueue";
import { onProtectedWipe } from "./protectedMedia";
import { loadProtectedVideoSource } from "./protectedVideoSource";
import { captureVideoPoster } from "./videoPoster";

export interface PosterJob {
  spaceId: string;
  epoch: number;
  memoryId: string;
  attachment: MemoryAttachment;
  width: () => number;
}

export function posterKindOf(mimeType: string): "video" | "pdf" | undefined {
  if (mimeType.startsWith("video/")) return "video";
  if (mimeType === "application/pdf") return "pdf";
  return undefined;
}

async function generatePoster(job: PosterJob): Promise<string> {
  const kind = posterKindOf(job.attachment.mime_type);
  if (!kind) throw new Error("No poster for this file");
  const started = performance.now();
  try {
    const jpeg =
      kind === "video"
        ? await captureVideoPoster(
            {
              spaceId: job.spaceId,
              epoch: job.epoch,
              mediaId: job.attachment.id,
            },
            loadProtectedVideoSource,
          )
        : await renderPdfFirstPage(
            attachmentUrl(job.attachment.id),
            job.width(),
          );
    const stored = await sessionSetPoster(
      job.spaceId,
      job.epoch,
      job.memoryId,
      job.attachment.content_hash,
      jpeg,
    );
    info(
      `Protected poster ${kind}: ${Math.round(performance.now() - started)} ms, ${Math.floor((jpeg.length * 3) / 4)} B`,
    );
    return stored.thumbnailId;
  } catch (error) {
    warn(`Protected poster ${kind} failed: ${String(error)}`);
    throw error;
  }
}

export const protectedPosters = createPosterQueue(
  (job: PosterJob) => job.attachment.id,
  generatePoster,
);

onProtectedWipe(protectedPosters.forgetAll);
