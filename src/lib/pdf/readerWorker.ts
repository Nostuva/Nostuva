import { PDFWorker } from "pdfjs-dist/legacy/build/pdf.mjs";

let shared: PDFWorker | null = null;

/**
 * One PDF.js worker for every document the reader opens, so opening a PDF
 * does not start a worker and load its script again. A loading task never
 * destroys a worker it was given; each document's state leaves the worker
 * when its task is destroyed.
 */
export function readerWorker(): PDFWorker {
  if (!shared || shared.destroyed) shared = new PDFWorker();
  return shared;
}

/** Ends the shared worker, for a protected space being wiped. */
export function releaseReaderWorker() {
  shared?.destroy();
  shared = null;
}
