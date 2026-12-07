import { invoke } from "@tauri-apps/api/core";
import {
  base64Bytes,
  verifyPdfOriginalBytes,
  type PdfAnnotationTarget,
} from "./annotations";

export const NATIVE_CHUNK_BYTES = 2 * 1024 * 1024;
const MAX_ORIGINAL_BYTES = 2 ** 31 - 1;

interface OriginalChunk {
  total: number;
  bytesBase64: string;
}

type ReadChunk = (
  target: PdfAnnotationTarget,
  offset: number,
  len: number,
) => Promise<OriginalChunk>;

function readChunkNatively(
  target: PdfAnnotationTarget,
  offset: number,
  len: number,
) {
  return invoke<OriginalChunk>("read_pdf_original_chunk", {
    target,
    offset,
    len,
  });
}

export async function readNativeOriginal(
  target: PdfAnnotationTarget,
  readChunk: ReadChunk = readChunkNatively,
): Promise<Uint8Array> {
  let bytes = new Uint8Array(0);
  let total = -1;
  let offset = 0;
  while (total < 0 || offset < total) {
    const chunk = await readChunk(target, offset, NATIVE_CHUNK_BYTES);
    if (total < 0) {
      if (
        !Number.isSafeInteger(chunk.total) ||
        chunk.total <= 0 ||
        chunk.total > MAX_ORIGINAL_BYTES
      ) {
        throw new Error("Couldn't read the complete original PDF");
      }
      total = chunk.total;
      bytes = new Uint8Array(total);
    } else if (chunk.total !== total) {
      throw new Error("The original PDF changed while it was being read");
    }
    const piece = base64Bytes(chunk.bytesBase64);
    if (piece.length !== Math.min(NATIVE_CHUNK_BYTES, total - offset)) {
      throw new Error("Couldn't read the complete original PDF");
    }
    bytes.set(piece, offset);
    offset += piece.length;
  }
  return verifyPdfOriginalBytes(bytes, target.originalContentHash);
}
