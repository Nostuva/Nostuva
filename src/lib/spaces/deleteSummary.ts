import type { DeletePreview } from "$lib/commands/protectedSpaces";

export function protectedDeleteSummary(
  name: string,
  preview: Pick<DeletePreview, "live" | "trashed">,
): string {
  const memories = `${preview.live} ${preview.live === 1 ? "memory" : "memories"}`;
  const trash = preview.trashed ? ` and ${preview.trashed} in Trash` : "";
  return `Delete ${name} and its ${memories}${trash} on every device? This can't be undone. Files other memories use stay.`;
}
