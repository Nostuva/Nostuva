type DocNode = {
  type?: string;
  text?: string;
  marks?: { type?: string }[];
  content?: DocNode[];
};

const PLAIN_NODE_TYPES = new Set(["doc", "paragraph", "text"]);

function isPlainNode(node: DocNode): boolean {
  if (!node.type || !PLAIN_NODE_TYPES.has(node.type)) return false;
  if (node.marks?.some(mark => mark.type === "veil")) return false;
  return (node.content ?? []).every(isPlainNode);
}

export function isPlainBody(body: string | null | undefined): boolean {
  if (!body) return true;
  try {
    const parsed: unknown = JSON.parse(body);
    if (parsed && typeof parsed === "object") {
      return isPlainNode(parsed as DocNode);
    }
  } catch {
    return true;
  }
  return true;
}

export function bodyFromPlainText(text: string): string | null {
  const lines = text.split("\n");
  if (lines.every(line => line.trim() === "")) return null;
  const content = lines.map(line =>
    line === ""
      ? { type: "paragraph" }
      : { type: "paragraph", content: [{ type: "text", text: line }] },
  );
  return JSON.stringify({ type: "doc", content });
}
