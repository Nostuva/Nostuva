import { DATE_CHIP_NAME, TAG_CHIP_NAME } from "./chipNames";
import { formatChipDate, formatChipDisplayDate } from "./dates";

interface ChipJson {
  type?: string;
  attrs?: Record<string, unknown>;
}

function chipText(
  node: ChipJson,
  formatDate: (iso: string) => string,
): string | null {
  if (node.type === DATE_CHIP_NAME) {
    return formatDate(String(node.attrs?.date ?? ""));
  }
  if (node.type === TAG_CHIP_NAME) {
    return `#${String(node.attrs?.name ?? "")}`;
  }
  return null;
}

export function chipPlainText(node: ChipJson): string | null {
  return chipText(node, formatChipDisplayDate);
}

export function chipStoredText(node: ChipJson): string | null {
  return chipText(node, formatChipDate);
}
