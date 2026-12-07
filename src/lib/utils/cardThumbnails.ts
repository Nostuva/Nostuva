import type { UiPreferences } from "$lib/types/uiPreferences";
import { uiPreferences } from "$lib/runes/uiPreferences.svelte";
import { info, warn } from "@tauri-apps/plugin-log";
import { saveAttachmentThumbnail } from "$lib/commands/thumbnails";
import { attachmentThumbnailUrl, attachmentUrl } from "./attachmentUrl";
import { renderPdfFirstPage } from "./pdfFirstPage";
import { createPosterFailures } from "./posterFailures";
import { createThumbnailLoader, type ThumbnailKind } from "./thumbnailLoader";
import { captureVideoPoster } from "./videoPoster";
import { forgetMissingThumbnail } from "$lib/scene/stillCache";

function thumbnailExists(id: string): Promise<boolean> {
  return new Promise(resolve => {
    const image = new Image();
    image.onload = () => resolve(true);
    image.onerror = () => resolve(false);
    image.src = attachmentThumbnailUrl(id);
  });
}

async function generateThumbnail(
  id: string,
  kind: ThumbnailKind,
  width: number,
) {
  const started = performance.now();
  try {
    const source = attachmentUrl(id);
    const jpeg =
      kind === "video"
        ? await captureVideoPoster(source)
        : await renderPdfFirstPage(source, width);
    const stored = await saveAttachmentThumbnail(id, jpeg);
    forgetMissingThumbnail(attachmentThumbnailUrl(id));
    info(
      `Card thumbnail ${kind} ${id}: ${Math.round(performance.now() - started)} ms, ${stored.byte_size} B, ${stored.width}x${stored.height}`,
    );
  } catch (error) {
    warn(`Card thumbnail ${kind} ${id} failed: ${String(error)}`);
    throw error;
  }
}

const failureStore = {
  read: () => uiPreferences.get("posterFailures"),
  write: (value: UiPreferences["posterFailures"]) =>
    uiPreferences.set("posterFailures", value),
};

export const cardThumbnails = createThumbnailLoader({
  exists: thumbnailExists,
  generate: generateThumbnail,
  urlFor: attachmentThumbnailUrl,
  failures: createPosterFailures(failureStore),
});
