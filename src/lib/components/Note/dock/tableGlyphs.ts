export type TableGlyph =
  | "rowAbove"
  | "rowBelow"
  | "rowDelete"
  | "columnLeft"
  | "columnRight"
  | "columnDelete"
  | "header"
  | "tableDelete";

const GRID =
  '<rect x="2.5" y="2.5" width="15" height="15" rx="2.5" fill="none" stroke="currentColor" stroke-opacity=".55"/><path d="M2.5 7.5h15M2.5 12.5h15M7.5 2.5v15M12.5 2.5v15" stroke="currentColor" stroke-opacity=".3"/>';

const BAND: Record<string, string> = {
  rowAbove: '<rect x="3" y="3" width="14" height="4" fill="currentColor"/>',
  rowBelow: '<rect x="3" y="13" width="14" height="4" fill="currentColor"/>',
  rowDelete: '<rect x="3" y="8" width="14" height="4" fill="currentColor"/>',
  columnLeft: '<rect x="3" y="3" width="4" height="14" fill="currentColor"/>',
  columnRight: '<rect x="13" y="3" width="4" height="14" fill="currentColor"/>',
  columnDelete: '<rect x="8" y="3" width="4" height="14" fill="currentColor"/>',
  header: '<rect x="3" y="3" width="14" height="4" fill="currentColor"/>',
};

const SIGN: Record<string, string> = {
  rowAbove: '<path d="M10 4.2v1.6M9.2 5h1.6" stroke="#0b0f14"/>',
  rowBelow: '<path d="M10 14.2v1.6M9.2 15h1.6" stroke="#0b0f14"/>',
  rowDelete: '<path d="M9.2 10h1.6" stroke="#0b0f14"/>',
  columnLeft: '<path d="M5 9.2v1.6M4.2 10h1.6" stroke="#0b0f14"/>',
  columnRight: '<path d="M15 9.2v1.6M14.2 10h1.6" stroke="#0b0f14"/>',
  columnDelete: '<path d="M9.2 10h1.6" stroke="#0b0f14"/>',
};

export function tableGlyph(kind: TableGlyph) {
  const open =
    '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 20" aria-hidden="true"';
  if (kind === "tableDelete") {
    return `${open}>${GRID}<path d="M6 6l8 8M14 6l-8 8" stroke="#ef6b6b" stroke-width="1.8" stroke-linecap="round"/></svg>`;
  }
  return `${open} stroke-width="1.2" stroke-linecap="round">${GRID}${BAND[kind]}${SIGN[kind] ?? ""}</svg>`;
}
