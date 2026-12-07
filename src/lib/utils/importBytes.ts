import { invoke } from "@tauri-apps/api/core";
import { pickedDocument } from "./androidDocuments";

export async function readImportBytes(file: Blob): Promise<Uint8Array> {
  const document = pickedDocument(file);
  if (document) {
    const chunks: Uint8Array[] = [];
    let length = 0;
    for (;;) {
      const chunk = await invoke<{ bytesBase64: string; done: boolean }>(
        "read_document_chunk",
        {
          uri: document.uri,
          offset: length,
          len: 2 * 1024 * 1024,
        },
      );
      const bytes = Uint8Array.from(atob(chunk.bytesBase64), char =>
        char.charCodeAt(0),
      );
      chunks.push(bytes);
      length += bytes.length;
      if (chunk.done) break;
      if (!bytes.length)
        throw new Error(
          "The document provider stopped returning data. Nothing was added.",
        );
    }
    const result = new Uint8Array(length);
    let offset = 0;
    for (const chunk of chunks) {
      result.set(chunk, offset);
      offset += chunk.length;
    }
    return result;
  }
  const bytes = new Uint8Array(await file.arrayBuffer());
  if (bytes.length === 0) {
    throw new Error(
      "The selected document returned no data. Nothing was added.",
    );
  }
  if (file.size > 0 && bytes.length !== file.size) {
    throw new Error(
      "The document read stopped before all bytes arrived. Nothing was added.",
    );
  }
  return bytes;
}
