import { isSealed } from "../utils/sealedAttachment";

interface ReaderMemory {
  type: string;
  payload_json?: string | null;
  attachments?: { mime_type?: string | null; sealed?: unknown }[] | null;
}

function payloadMime(memory: ReaderMemory): string | undefined {
  try {
    const payload = JSON.parse(memory.payload_json ?? "{}");
    return payload.mime_type || payload.mimeType;
  } catch {
    return undefined;
  }
}

export function isPdfReader(memory: ReaderMemory): boolean {
  return (
    memory.type === "document" && payloadMime(memory) === "application/pdf"
  );
}

export function readsPdfInline(memory: ReaderMemory): boolean {
  return (
    isPdfReader(memory) &&
    !isSealed(memory.attachments?.[0] as Parameters<typeof isSealed>[0])
  );
}
