interface Node {
  type?: string;
  attrs?: Record<string, unknown>;
  content?: Node[];
  [key: string]: unknown;
}

const ATTACHMENT_SRC =
  /^(attachment:\/\/(?:localhost\/)?|http:\/\/attachment\.localhost\/)([0-9a-fA-F]+)(\?.*)?$/;

function rewrite(body: string, swap: (id: string) => string | undefined) {
  let parsed: Node;
  try {
    parsed = JSON.parse(body);
  } catch {
    return body;
  }
  if (!parsed || typeof parsed !== "object") return body;
  let changed = false;
  const visit = (node: Node) => {
    const attrs = node.attrs;
    if (attrs) {
      if (node.type === "image" && typeof attrs.src === "string") {
        const match = attrs.src.match(ATTACHMENT_SRC);
        const swapped = match ? swap(match[2]) : undefined;
        if (match && swapped) {
          attrs.src = `attachment://${swapped}${match[3] ?? ""}`;
          changed = true;
        }
      }
      if (typeof attrs.attachmentId === "string") {
        const swapped = swap(attrs.attachmentId);
        if (swapped) {
          attrs.attachmentId = swapped;
          changed = true;
        }
      }
    }
    node.content?.forEach(visit);
  };
  visit(parsed);
  return changed ? JSON.stringify(parsed) : body;
}

export interface SealedFile {
  id: string;
  content_hash: string;
}

export function bodyForEditor(
  body: string | null | undefined,
  files: readonly SealedFile[],
): string | undefined {
  if (!body) return body ?? undefined;
  const mediaOf = new Map(files.map(file => [file.content_hash, file.id]));
  return rewrite(body, id => mediaOf.get(id.toLowerCase()));
}

export function bodyForSeal(
  body: string,
  files: readonly SealedFile[],
): string {
  const hashOf = new Map(files.map(file => [file.id, file.content_hash]));
  return rewrite(body, id => hashOf.get(id.toLowerCase()));
}
