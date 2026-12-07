import { invoke } from "@tauri-apps/api/core";
import type { PDFDocumentProxy } from "pdfjs-dist/types/src/display/api";
import { EncryptedPDFError, PDFDocument, rgb } from "pdf-lib";
import { sha256 } from "@noble/hashes/sha2.js";
import { arrowOutline } from "./shapeEditing";
import { isStroke, resolveShapeStyle } from "./shapeStyle";

export interface PdfShape {
  id: string;
  page: number;
  type: "rect" | "ellipse" | "arrow" | "line";
  x0: number;
  y0: number;
  x1: number;
  y1: number;
  color: string;
  opacity: number;
  strokeColor?: string;
  strokeWidth?: number;
  filled?: boolean;
  // The b141 head scale sets both dimensions until a separate height is saved.
  headSize?: number;
  headHeight?: number;
}

export interface PdfAnnotationTarget {
  memoryId: string;
  originalContentHash: string;
  spaceId?: string;
  epoch?: number;
}

export interface PdfAnnotationLayer {
  format: 1;
  pdfDeltaBase64: string;
  shapes: PdfShape[];
}

export interface PdfAnnotationState {
  revision: string | null;
  layer: PdfAnnotationLayer | null;
}

const terminalSaveFailures = new Set([
  "Resolve this memory's sync conflict before saving PDF annotations",
  "PDF memory not found or deleted",
  "PDF memory not found",
  "memory not found",
  "The PDF annotation layer is too large",
  "This plain file needs repair after an older preview. Unlock the space containing its protected copy once to restore it.",
  "This space is locked",
  "The space was locked again while this was running",
  "This space does not exist",
]);

export function isTerminalPdfSaveFailure(failure: string): boolean {
  return terminalSaveFailures.has(failure.replace(/^Error:\s*/, ""));
}

export async function verifyPdfOriginalBytes(
  bytes: Uint8Array,
  expectedHash: string,
): Promise<Uint8Array> {
  const digest = globalThis.crypto?.subtle
    ? new Uint8Array(
        await crypto.subtle.digest("SHA-256", bytes as Uint8Array<ArrayBuffer>),
      )
    : sha256(bytes);
  const actualHash = Array.from(digest, byte =>
    byte.toString(16).padStart(2, "0"),
  ).join("");
  if (actualHash !== expectedHash) {
    throw new Error("The original PDF did not match its imported hash.");
  }
  return bytes;
}

/**
 * Rust hashes the stored original (cached per file for the app run) and
 * returns its length. The caller compares it with the length PDF.js was
 * given, so a range-read original is verified without copying it here.
 */
export async function verifiedPdfOriginalSize(
  target: PdfAnnotationTarget,
): Promise<number> {
  const { byteSize } = await invoke<{ byteSize: number }>(
    "verify_pdf_original",
    { target },
  );
  return byteSize;
}

export function loadPdfAnnotationLayer(
  target: PdfAnnotationTarget,
): Promise<PdfAnnotationState> {
  return invoke("load_pdf_annotation_layer", { target });
}

export function savePdfAnnotationLayer(
  target: PdfAnnotationTarget,
  expectedRevision: string | null,
  layer: PdfAnnotationLayer,
): Promise<string> {
  const sealed = target.spaceId !== undefined;
  if (sealed) {
    return invoke("session_save_pdf_annotation_layer", {
      target,
      expectedRevision,
      layer,
    });
  }
  return invoke("save_pdf_annotation_layer", {
    target,
    expectedRevision,
    layer,
  });
}

type NativeBase64 = {
  fromBase64?: (text: string) => Uint8Array;
};

export function base64Bytes(text: string): Uint8Array {
  const native = Uint8Array as unknown as NativeBase64;
  if (typeof native.fromBase64 === "function") return native.fromBase64(text);
  const binary = atob(text);
  const bytes = new Uint8Array(binary.length);
  for (let index = 0; index < binary.length; index++)
    bytes[index] = binary.charCodeAt(index);
  return bytes;
}

export function bytesBase64(bytes: Uint8Array): string {
  const native = bytes as unknown as { toBase64?: () => string };
  if (typeof native.toBase64 === "function") return native.toBase64();
  let binary = "";
  for (let offset = 0; offset < bytes.length; offset += 0x8000) {
    binary += String.fromCharCode(...bytes.subarray(offset, offset + 0x8000));
  }
  return btoa(binary);
}

export function layerDelta(layer: PdfAnnotationLayer | null): Uint8Array {
  return layer?.pdfDeltaBase64
    ? base64Bytes(layer.pdfDeltaBase64)
    : new Uint8Array();
}

export function joinPdfBytes(original: Uint8Array, delta: Uint8Array) {
  const bytes = new Uint8Array(original.length + delta.length);
  bytes.set(original);
  bytes.set(delta, original.length);
  return bytes;
}

export function annotationDocumentBytes(
  original: Uint8Array,
  layer: PdfAnnotationLayer | null,
): Uint8Array {
  return joinPdfBytes(original, layerDelta(layer));
}

/** The open document is its original followed by this delta. */
export interface PdfOpenedFrom {
  delta: Uint8Array;
}

type IncrementalSave = (
  printToPdf: undefined,
  options: { incrementOnly: boolean },
) => Promise<Uint8Array>;

const INCREMENT_START = /^(?:\r?\n)?\d+ \d+ obj\b/;
const INCREMENT_END = /%%EOF\r?\n?$/;

function latin1(bytes: Uint8Array): string {
  let text = "";
  for (let offset = 0; offset < bytes.length; offset += 0x8000)
    text += String.fromCharCode(...bytes.subarray(offset, offset + 0x8000));
  return text;
}

export function isIncrementalUpdate(bytes: Uint8Array): boolean {
  if (!bytes.length) return true;
  return (
    INCREMENT_START.test(latin1(bytes.subarray(0, 64))) &&
    INCREMENT_END.test(latin1(bytes.subarray(Math.max(0, bytes.length - 16))))
  );
}

/**
 * The incremental update PDF.js appends for the open document's unsaved
 * annotation changes, without the bytes it was opened from. The pinned
 * PDF.js patch adds `incrementOnly`, so saving never loads or copies the
 * whole file.
 */
async function savedIncrement(pdfDoc: PDFDocumentProxy): Promise<Uint8Array> {
  if (!pdfDoc.annotationStorage?.size) return new Uint8Array();
  const save = pdfDoc.saveDocument as unknown as IncrementalSave;
  const increment = await save.call(pdfDoc, undefined, {
    incrementOnly: true,
  });
  if (!isIncrementalUpdate(increment))
    throw new Error("PDF.js did not produce an incremental update");
  return increment;
}

export async function capturePdfAnnotationLayer(
  openedFrom: PdfOpenedFrom,
  pdfDoc: PDFDocumentProxy,
  shapes: PdfShape[],
): Promise<PdfAnnotationLayer> {
  const increment = await savedIncrement(pdfDoc);
  const delta = increment.length
    ? joinPdfBytes(openedFrom.delta, increment)
    : openedFrom.delta;
  return {
    format: 1,
    pdfDeltaBase64: bytesBase64(delta),
    shapes: shapes.map(shape => ({ ...shape })),
  };
}

async function savedPdfDocument(pdfDoc: PDFDocumentProxy): Promise<Uint8Array> {
  return pdfDoc.annotationStorage?.size
    ? pdfDoc.saveDocument()
    : pdfDoc.getData();
}

function shapeColor(hex: string) {
  const digits = hex.slice(1);
  const expanded =
    digits.length === 3 ? [...digits].map(c => c + c).join("") : digits;
  const value = parseInt(expanded, 16);
  return rgb(
    ((value >> 16) & 255) / 255,
    ((value >> 8) & 255) / 255,
    (value & 255) / 255,
  );
}

export async function exportPdfBytes(
  version: "original" | "annotated",
  original: Uint8Array,
  pdfDoc: PDFDocumentProxy,
  shapes: PdfShape[],
): Promise<Uint8Array> {
  if (version === "original") return original.slice();
  return exportAnnotatedPdfBytes(pdfDoc, shapes);
}

export async function exportAnnotatedPdfBytes(
  pdfDoc: PDFDocumentProxy,
  shapes: PdfShape[],
): Promise<Uint8Array> {
  const bytes = await savedPdfDocument(pdfDoc);
  if (!shapes.length) return bytes;
  const pdf = await exportDocument(bytes);
  for (const shape of shapes) {
    const page = pdf.getPage(shape.page - 1);
    const sourcePage = await pdfDoc.getPage(shape.page);
    const viewport = sourcePage.getViewport({ scale: 1 });
    const [ax, ay] = viewport.convertToPdfPoint(
      shape.x0 * viewport.width,
      shape.y0 * viewport.height,
    );
    const [bx, by] = viewport.convertToPdfPoint(
      shape.x1 * viewport.width,
      shape.y1 * viewport.height,
    );
    const style = resolveShapeStyle(shape, "export");
    const outline = shapeColor(style.stroke);
    const outlined =
      shape.type === "arrow" && shape.strokeWidth !== undefined
        ? arrowOutline(
            { x: ax, y: ay },
            { x: bx, y: by },
            style.width,
            shape.headSize,
            shape.headHeight,
          )
        : null;
    if (outlined) {
      const [first, ...rest] = outlined;
      page.drawSvgPath(
        `M ${first.x} ${-first.y} ${rest.map(p => `L ${p.x} ${-p.y}`).join(" ")} Z`,
        {
          x: 0,
          y: 0,
          color: outline,
          opacity: style.strokeOpacity,
          borderWidth: 0,
        },
      );
    } else if (isStroke(shape.type)) {
      page.drawLine({
        start: { x: ax, y: ay },
        end: { x: bx, y: by },
        color: outline,
        thickness: style.width,
        opacity: style.strokeOpacity,
      });
      const angle = Math.atan2(by - ay, bx - ax);
      if (shape.type === "arrow") {
        const head = Math.max(8, Math.hypot(bx - ax, by - ay) * 0.12);
        for (const turn of [Math.PI - 0.4, Math.PI + 0.4]) {
          page.drawLine({
            start: { x: bx, y: by },
            end: {
              x: bx + head * Math.cos(angle + turn),
              y: by + head * Math.sin(angle + turn),
            },
            color: outline,
            thickness: style.width,
            opacity: style.strokeOpacity,
          });
        }
      }
    } else {
      const x = Math.min(ax, bx);
      const y = Math.min(ay, by);
      const width = Math.abs(bx - ax);
      const height = Math.abs(by - ay);
      const paint = {
        ...(style.fill
          ? { color: shapeColor(style.fill), opacity: style.fillOpacity }
          : {}),
        ...(style.border
          ? {
              borderColor: outline,
              borderWidth: style.width,
              borderOpacity: style.strokeOpacity,
            }
          : {}),
      };
      if (shape.type === "rect") {
        page.drawRectangle({ x, y, width, height, ...paint });
      } else {
        page.drawEllipse({
          x: x + width / 2,
          y: y + height / 2,
          xScale: width / 2,
          yScale: height / 2,
          ...paint,
        });
      }
    }
  }
  return pdf.save();
}

async function exportDocument(bytes: Uint8Array): Promise<PDFDocument> {
  try {
    return await PDFDocument.load(bytes);
  } catch (error) {
    if (
      !(error instanceof Error) ||
      error.message !== new EncryptedPDFError().message
    )
      throw error;
    const blank = await PDFDocument.create();
    blank.addPage();
    const { getDocument } = await import("pdfjs-dist/legacy/build/pdf.mjs");
    const task = getDocument({ data: bytes.slice() });
    try {
      const document = await task.promise;
      // PDF.js retains encryption for a single source, so merge a disposable blank page.
      const merged = await document.extractPages([
        { document: null },
        { document: await blank.save() },
      ]);
      if (!merged) throw new Error("Couldn't create the annotated PDF export");
      const result = await PDFDocument.load(merged);
      result.removePage(result.getPageCount() - 1);
      return result;
    } finally {
      await task.destroy();
    }
  }
}

const OBJECT_HEADER = /(?:^|[\r\n])(\d+) (\d+) obj\b/g;
const OBJECT_END = /[\r\n]endobj\b/g;
const REFERENCE = /(\d+) (\d+) R/g;

interface DeltaObject {
  num: number;
  gen: number;
  body: string;
}

function refKey(num: number, gen: number) {
  return `${num} ${gen}`;
}

/**
 * Every object an incremental update defines, the latest definition winning,
 * and every annotation any page definition in it has listed.
 */
function deltaObjects(delta: Uint8Array) {
  const text = latin1(delta);
  const objects = new Map<string, DeltaObject>();
  const everListed = new Set<string>();
  OBJECT_HEADER.lastIndex = 0;
  for (
    let header = OBJECT_HEADER.exec(text);
    header;
    header = OBJECT_HEADER.exec(text)
  ) {
    const num = Number(header[1]);
    const gen = Number(header[2]);
    OBJECT_END.lastIndex = OBJECT_HEADER.lastIndex;
    const end = OBJECT_END.exec(text);
    const stop = end ? end.index : text.length;
    const body = text.slice(OBJECT_HEADER.lastIndex, stop);
    const stream = body.search(/\bstream[\r\n]/);
    const head = stream < 0 ? body : body.slice(0, stream);
    objects.set(refKey(num, gen), { num, gen, body: head });
    if (isPage(head)) for (const ref of pageAnnots(head)) everListed.add(ref);
    OBJECT_HEADER.lastIndex = end ? end.index + 1 : text.length;
  }
  return { objects, everListed };
}

function isAnnotation(body: string) {
  return /\/Type\s*\/Annot\b/.test(body);
}

function isPage(body: string) {
  return /\/Type\s*\/Page\b(?!s)/.test(body);
}

function references(text: string): string[] {
  return [...text.matchAll(REFERENCE)].map(match =>
    refKey(Number(match[1]), Number(match[2])),
  );
}

function pageAnnots(body: string): string[] {
  const at = body.search(/\/Annots\s*\[/);
  if (at < 0) return [];
  const open = body.indexOf("[", at);
  const close = body.indexOf("]", open);
  return references(body.slice(open, close < 0 ? body.length : close));
}

function pageReference(body: string): string | null {
  const match = /\/P\s+(\d+) (\d+) R/.exec(body);
  return match ? refKey(Number(match[1]), Number(match[2])) : null;
}

/**
 * Counts the annotations an annotation layer adds or changes, and the pages
 * they are on, from the layer's own bytes: an annotation counts when its
 * object is defined by the delta and a page still lists it. The original is
 * never read; `pageIndexOf` resolves a page reference in the open document.
 */
export async function countPdfMarks(
  layer: PdfAnnotationLayer | null,
  pageIndexOf: (ref: { num: number; gen: number }) => Promise<number | null>,
): Promise<{ count: number; pages: number }> {
  const pages = new Set<number | string>(
    layer?.shapes.map(shape => shape.page - 1) ?? [],
  );
  let count = layer?.shapes.length ?? 0;
  if (!layer?.pdfDeltaBase64) return { count, pages: pages.size };
  const { objects, everListed } = deltaObjects(
    base64Bytes(layer.pdfDeltaBase64),
  );
  const listedBy = new Map<string, string[]>();
  const pageBodies = new Map<string, string>();
  for (const [key, object] of objects) {
    if (!isPage(object.body)) continue;
    pageBodies.set(key, object.body);
    for (const annotation of pageAnnots(object.body))
      listedBy.set(annotation, [...(listedBy.get(annotation) ?? []), key]);
  }
  const pageNumbers = new Map<string, number | string>();
  async function pageOf(key: string) {
    if (!pageNumbers.has(key)) {
      const [num, gen] = key.split(" ").map(Number);
      pageNumbers.set(
        key,
        (await pageIndexOf({ num, gen }).catch(() => null)) ?? key,
      );
    }
    return pageNumbers.get(key)!;
  }
  for (const [key, object] of objects) {
    if (!isAnnotation(object.body)) continue;
    const listing = listedBy.get(key);
    if (listing) {
      for (const page of listing) {
        count++;
        pages.add(await pageOf(page));
      }
      continue;
    }
    const owner = pageReference(object.body);
    if ((owner && pageBodies.has(owner)) || everListed.has(key)) continue;
    count++;
    if (owner) pages.add(await pageOf(owner));
  }
  return { count, pages: pages.size };
}
