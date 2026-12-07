import { PDFDataRangeTransport } from "pdfjs-dist/legacy/build/pdf.mjs";

export const PDF_RANGE_CHUNK_SIZE = 256 * 1024;

type FetchRange = typeof fetch;

export function rangeHeaderValue(begin: number, exclusiveEnd: number): string {
  return `bytes=${begin}-${exclusiveEnd - 1}`;
}

export function totalLengthFromContentRange(
  contentRange: string | null,
): number | null {
  const match = contentRange?.match(/^bytes\s+\d+-\d+\/(\d+)$/i);
  return match ? Number(match[1]) : null;
}

async function fetchSpan(
  fetchRange: FetchRange,
  url: string,
  begin: number,
  exclusiveEnd: number,
) {
  return fetchRange(url, {
    headers: { Range: rangeHeaderValue(begin, exclusiveEnd) },
  });
}

async function readPartialBody(response: Response): Promise<Uint8Array | null> {
  if (response.status !== 206) {
    await response.body?.cancel();
    return null;
  }
  return new Uint8Array(await response.arrayBuffer());
}

function startFromContentRange(contentRange: string | null): number | null {
  const match = contentRange?.match(/^bytes\s+(\d+)-\d+\/\d+$/i);
  return match ? Number(match[1]) : null;
}

async function fetchCompleteSpan(
  fetchRange: FetchRange,
  url: string,
  begin: number,
  exclusiveEnd: number,
  expectedTotal?: number,
): Promise<Uint8Array> {
  const span = new Uint8Array(exclusiveEnd - begin);
  let cursor = begin;
  while (cursor < exclusiveEnd) {
    const response = await fetchSpan(fetchRange, url, cursor, exclusiveEnd);
    const answeredStart = startFromContentRange(
      response.headers.get("Content-Range"),
    );
    const piece = await readPartialBody(response);
    const progress = piece?.length ?? 0;
    if (
      !piece ||
      progress === 0 ||
      answeredStart !== cursor ||
      progress > exclusiveEnd - cursor ||
      (expectedTotal !== undefined &&
        totalLengthFromContentRange(response.headers.get("Content-Range")) !==
          expectedTotal)
    ) {
      throw new Error(
        `Range ${cursor}-${exclusiveEnd - 1} answered ${response.status} with ${progress} bytes`,
      );
    }
    span.set(piece, cursor - begin);
    cursor += progress;
  }
  return span;
}

class AttachmentRangeTransport extends PDFDataRangeTransport {
  constructor(
    private readonly url: string,
    private readonly fetchRange: FetchRange,
    private readonly onFailure: (reason: unknown) => void,
    private readonly originalLength: number,
    private readonly tail: Uint8Array,
    initialData: Uint8Array,
  ) {
    super(originalLength + tail.length, initialData);
  }

  requestDataRange(begin: number, exclusiveEnd: number) {
    const clampedEnd = Math.min(exclusiveEnd, this.length);
    this.deliverSpanOrFail(begin, clampedEnd);
  }

  private async deliverSpanOrFail(begin: number, exclusiveEnd: number) {
    try {
      const fromOriginal = Math.min(exclusiveEnd, this.originalLength);
      const head =
        begin < fromOriginal
          ? await fetchCompleteSpan(
              this.fetchRange,
              this.url,
              begin,
              fromOriginal,
              this.originalLength,
            )
          : new Uint8Array();
      if (exclusiveEnd <= this.originalLength) {
        this.onDataRange(begin, head);
        return;
      }
      const tailStart =
        Math.max(begin, this.originalLength) - this.originalLength;
      const tailEnd = exclusiveEnd - this.originalLength;
      this.onDataRange(
        begin,
        joinBytes(head, this.tail.subarray(tailStart, tailEnd)),
      );
    } catch (failure) {
      this.onFailure(failure);
    }
  }
}

function joinBytes(head: Uint8Array, tail: Uint8Array): Uint8Array {
  if (!head.length) return tail.slice();
  const joined = new Uint8Array(head.length + tail.length);
  joined.set(head);
  joined.set(tail, head.length);
  return joined;
}

/**
 * Opens the original at `url` as a range-read PDF. A non-empty `tail` (an
 * annotation layer's incremental update) is served after the original's last
 * byte, so PDF.js sees `original + tail` without either being copied whole.
 */
export async function openPdfRangeTransport(
  url: string,
  onFailure: (reason: unknown) => void,
  fetchRange: FetchRange = fetch,
  tail: Uint8Array = new Uint8Array(),
): Promise<PDFDataRangeTransport | null> {
  try {
    const response = await fetchSpan(fetchRange, url, 0, PDF_RANGE_CHUNK_SIZE);
    const contentRange = response.headers.get("Content-Range");
    const totalLength = totalLengthFromContentRange(contentRange);
    const firstChunk = await readPartialBody(response);
    if (
      !firstChunk ||
      totalLength === null ||
      startFromContentRange(contentRange) !== 0 ||
      firstChunk.length > totalLength
    )
      return null;
    return new AttachmentRangeTransport(
      url,
      fetchRange,
      onFailure,
      totalLength,
      tail,
      firstChunk.length === totalLength
        ? joinBytes(firstChunk, tail)
        : firstChunk,
    );
  } catch {
    return null;
  }
}

export async function readPdfSourceBytes(
  url: string,
  fetchRange: FetchRange = fetch,
): Promise<Uint8Array> {
  const response = await fetchSpan(fetchRange, url, 0, PDF_RANGE_CHUNK_SIZE);
  if (response.status === 200)
    return new Uint8Array(await response.arrayBuffer());
  const contentRange = response.headers.get("Content-Range");
  const total = totalLengthFromContentRange(contentRange);
  const first = await readPartialBody(response);
  if (
    !first ||
    !first.length ||
    startFromContentRange(contentRange) !== 0 ||
    total === null ||
    !Number.isSafeInteger(total) ||
    total < first.length
  ) {
    throw new Error("Couldn't read the original PDF");
  }
  const bytes = new Uint8Array(total);
  bytes.set(first);
  for (let offset = first.length; offset < total;) {
    const end = Math.min(offset + PDF_RANGE_CHUNK_SIZE, total);
    const piece = await fetchCompleteSpan(fetchRange, url, offset, end, total);
    bytes.set(piece, offset);
    offset = end;
  }
  return bytes;
}
