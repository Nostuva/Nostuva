import { type } from "@tauri-apps/plugin-os";
import {
  getDocument,
  GlobalWorkerOptions,
  PDFDataRangeTransport,
} from "pdfjs-dist/legacy/build/pdf.mjs";
import pdfWorkerUrl from "pdfjs-dist/legacy/build/pdf.worker.mjs?url";
import { canvasToJpegBase64 } from "./canvasJpeg";
import { pdfThumbnailScale } from "./thumbnailSize";

const PDF_RANGE_BYTES = 64 * 1024;

async function readPdfRange(
  url: string,
  begin: number,
  end: number,
  signal?: AbortSignal,
) {
  const response = await fetch(url, {
    headers: { Range: `bytes=${begin}-${end - 1}` },
    cache: "no-store",
    signal,
  });
  const range = response.headers
    .get("Content-Range")
    ?.match(/^bytes (\d+)-(\d+)\/(\d+)$/);
  const total = Number(range?.[3]);
  if (
    response.status !== 206 ||
    !range ||
    !Number.isSafeInteger(total) ||
    Number(range[1]) !== begin ||
    Number(range[2]) !== Math.min(end, total) - 1
  ) {
    await response.body?.cancel();
    throw new Error(`PDF byte range refused (${response.status})`);
  }
  const bytes = new Uint8Array(await response.arrayBuffer());
  if (bytes.length !== Math.min(end, total) - begin) {
    throw new Error("PDF byte range length mismatch");
  }
  return { bytes, total };
}

class PdfPreviewRange extends PDFDataRangeTransport {
  private controller = new AbortController();

  constructor(
    private url: string,
    length: number,
    initialData: Uint8Array,
    private fail: (error: unknown) => void,
  ) {
    super(length, initialData, true);
  }

  requestDataRange(begin: number, end: number) {
    this.read(begin, end)
      .then(bytes => {
        if (!this.controller.signal.aborted) this.onDataRange(begin, bytes);
      })
      .catch(error => {
        if (!this.controller.signal.aborted) this.fail(error);
      });
  }

  private async read(begin: number, end: number) {
    const limit = Math.min(end, this.length);
    const bytes = new Uint8Array(limit - begin);
    for (let offset = begin; offset < limit;) {
      const part = await readPdfRange(
        this.url,
        offset,
        Math.min(offset + PDF_RANGE_BYTES, limit),
        this.controller.signal,
      );
      if (part.total !== this.length) {
        throw new Error("PDF byte range source changed");
      }
      bytes.set(part.bytes, offset - begin);
      offset += part.bytes.length;
    }
    return bytes;
  }

  abort() {
    this.controller.abort();
  }
}

export async function renderPdfFirstPage(
  url: string,
  targetWidth: number,
): Promise<string> {
  GlobalWorkerOptions.workerSrc = pdfWorkerUrl;
  const ranged = type() === "linux" && url.startsWith("attachment://");
  let fail!: (error: unknown) => void;
  const failure = new Promise<never>((_, reject) => (fail = reject));
  const initial = ranged
    ? await readPdfRange(url, 0, PDF_RANGE_BYTES)
    : undefined;
  const range = initial
    ? new PdfPreviewRange(url, initial.total, initial.bytes, fail)
    : undefined;
  const task = getDocument({
    ...(range ? { range } : { url }),
    useWorkerFetch: false,
    isOffscreenCanvasSupported: false,
    disableRange: !range,
    disableStream: true,
    disableAutoFetch: !!range,
    rangeChunkSize: PDF_RANGE_BYTES,
  });
  try {
    const pdf = await Promise.race([task.promise, failure]);
    const page = await Promise.race([pdf.getPage(1), failure]);
    const natural = page.getViewport({ scale: 1 });
    const viewport = page.getViewport({
      scale: pdfThumbnailScale(natural.width, natural.height, targetWidth),
    });
    const canvas = document.createElement("canvas");
    canvas.width = Math.ceil(viewport.width);
    canvas.height = Math.ceil(viewport.height);
    const context = canvas.getContext("2d")!;
    context.fillStyle = "#fff";
    context.fillRect(0, 0, canvas.width, canvas.height);
    await Promise.race([
      page.render({ canvas, canvasContext: context, viewport }).promise,
      failure,
    ]);
    return canvasToJpegBase64(canvas);
  } finally {
    range?.abort();
    await task.destroy();
  }
}
