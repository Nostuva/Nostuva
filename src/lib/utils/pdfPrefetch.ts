import { type } from "@tauri-apps/plugin-os";
import {
  getDocument,
  GlobalWorkerOptions,
} from "pdfjs-dist/legacy/build/pdf.mjs";
import { debug, warn } from "@tauri-apps/plugin-log";
import pdfWorkerUrl from "pdfjs-dist/legacy/build/pdf.worker.mjs?url";
import { attachmentUrl } from "./attachmentUrl";
import {
  PREFETCH_MAX_ENTRIES,
  PREFETCH_TTL_MS,
  oldestOverflow,
  withinPrefetchBudget,
} from "./pdfPrefetchBudget";

type CacheEntry = {
  task: ReturnType<typeof getDocument>;
  timer: ReturnType<typeof setTimeout>;
};

const cache = new Map<string, CacheEntry>();
let workerInitialized = false;

function ensureWorker() {
  if (workerInitialized) return;
  GlobalWorkerOptions.workerSrc = pdfWorkerUrl;
  workerInitialized = true;
  debug("Initialized PDF.js worker for prefetch");
}

function evict(attachmentId: string) {
  const entry = cache.get(attachmentId);
  if (!entry) return;
  clearTimeout(entry.timer);
  cache.delete(attachmentId);
  debug(`Evicting prefetched PDF for attachment ${attachmentId}`);
  entry.task.destroy().catch(destroyError => {
    warn(
      `Failed to destroy evicted prefetched PDF for attachment ${attachmentId}: ${String(destroyError)}`,
    );
  });
}

export function prefetchPdf(attachmentId: string, size?: number): void {
  if (!withinPrefetchBudget(size)) {
    debug(
      `Skipping PDF prefetch; attachment ${attachmentId} is outside the prefetch size budget`,
    );
    return;
  }

  if (cache.has(attachmentId)) {
    debug(
      `Skipping PDF prefetch; attachment ${attachmentId} is already cached`,
    );
    return;
  }

  ensureWorker();

  debug(`Starting PDF prefetch for attachment ${attachmentId}`);

  const task = getDocument({
    url: attachmentUrl(attachmentId),
    useWorkerFetch: false,
    isOffscreenCanvasSupported: false,
    disableRange: !["linux", "macos"].includes(type()),
  });

  task.promise
    .then(doc => {
      debug(
        `Completed PDF prefetch for attachment ${attachmentId}: ${doc.numPages} pages`,
      );
    })
    .catch(prefetchError => {
      const entry = cache.get(attachmentId);
      if (entry) {
        clearTimeout(entry.timer);
        cache.delete(attachmentId);
      }

      warn(
        `PDF prefetch failed for attachment ${attachmentId}: ${String(prefetchError)}`,
      );

      try {
        task.destroy();
      } catch (destroyError) {
        warn(
          `Failed to destroy prefetch task for attachment ${attachmentId}: ${String(destroyError)}`,
        );
      }
    });

  const timer = setTimeout(() => evict(attachmentId), PREFETCH_TTL_MS);

  cache.set(attachmentId, { task, timer });
  for (const stale of oldestOverflow(cache.keys(), PREFETCH_MAX_ENTRIES)) {
    evict(stale);
  }
}

export function consumePrefetch(
  attachmentId: string,
): ReturnType<typeof getDocument> | null {
  const entry = cache.get(attachmentId);
  if (!entry) {
    debug(`No prefetched PDF available for attachment ${attachmentId}`);
    return null;
  }

  clearTimeout(entry.timer);
  cache.delete(attachmentId);
  debug(`Consuming prefetched PDF for attachment ${attachmentId}`);
  return entry.task;
}
