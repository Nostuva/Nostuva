import { tableGlyph } from "./tableGlyphs";

const open =
  '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">';

function glyph(body: string) {
  return `${open}${body}</svg>`;
}

export const icons = {
  image: glyph('<path d="M4 5h16v14H4zM4 16l5-5 4 4 3-3 4 4M9 9h.01"/>'),
  divider: glyph('<path d="M4 12h16"/>'),
  table: glyph('<path d="M4 5h16v14H4zM4 10h16M4 15h16M10 5v14"/>'),
  plus: glyph('<path d="M12 5v14M5 12h14"/>'),
  undo: glyph('<path d="M9 14 4 9l5-5M4 9h10a6 6 0 0 1 0 12h-3"/>'),
  redo: glyph('<path d="m15 14 5-5-5-5M20 9H10a6 6 0 0 0 0 12h3"/>'),
  chevronDown: glyph('<path d="m6 9 6 6 6-6"/>'),
  chevronUp: glyph('<path d="m6 15 6-6 6 6"/>'),
  dockMinimize: glyph(
    '<rect x="3.5" y="5" width="17" height="14" rx="3.5"/><path d="M3.5 14.5h17"/><path d="M4.4 14.9h15.2v.7a2.9 2.9 0 0 1-2.9 2.9H7.3a2.9 2.9 0 0 1-2.9-2.9z" fill="currentColor" stroke="none"/>',
  ),
  dockRestore: glyph(
    '<rect x="3.5" y="5" width="17" height="14" rx="3.5"/><path d="M3.5 14.5h17"/>',
  ),
  chevronRight: glyph('<path d="m9 6 6 6-6 6"/>'),
  bold: glyph(
    '<path d="M7 4.5h6a3.5 3.5 0 0 1 0 7H7zM7 11.5h7a3.75 3.75 0 0 1 0 7.5H7z"/>',
  ),
  italic: glyph('<path d="M10 5h8M6 19h8M14.5 5l-5 14"/>'),
  underline: glyph('<path d="M7 4v7a5 5 0 0 0 10 0V4M5 20h14"/>'),
  strike: glyph(
    '<path d="M5 12h14M16.5 7.5C16 5.8 14.3 5 12 5 9.5 5 8 6.2 8 8c0 1.2.7 2 2 2.6M8.5 16.5C9 18.2 10.6 19 12.5 19c2.4 0 3.8-1.2 3.8-3 0-1-.4-1.7-1.3-2.3"/>',
  ),
  link: glyph(
    '<path d="M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1"/>',
  ),
  unlink: glyph(
    '<path d="M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1M4 4l16 16"/>',
  ),
  external: glyph('<path d="M14 4h6v6M20 4l-9 9M18 14v5H5V6h5"/>'),
  edit: glyph('<path d="M4 20h4L19 9l-4-4L4 16zM13 7l4 4"/>'),
  code: glyph('<path d="m8 8-5 4 5 4M16 8l5 4-5 4M14 5l-4 14"/>'),
  size: glyph('<path d="M3 19 8 6l5 13M5 14h6M15 19l3-8 3 8M16 17h4"/>'),
  colour: glyph(
    '<path d="M6 17 12 4l6 13M8 12h8"/><path d="M5 21h14" stroke-width="2.4"/>',
  ),
  highlight: glyph('<path d="m14 4 6 6-8 8H6v-6zM6 18l-2 2M4 20h6"/>'),
  subscript: glyph(
    '<path d="m4 6 8 9M12 6l-8 9M16 18.5c0-1.5 3.5-1.5 3.5-3.5a1.7 1.7 0 0 0-3.3-.5M16 21h4.5"/>',
  ),
  superscript: glyph(
    '<path d="m4 9 8 9M12 9l-8 9M16 8.5c0-1.5 3.5-1.5 3.5-3.5a1.7 1.7 0 0 0-3.3-.5M16 11h4.5"/>',
  ),
  alignLeft: glyph('<path d="M4 6h16M4 10h10M4 14h16M4 18h10"/>'),
  alignCenter: glyph('<path d="M4 6h16M7 10h10M4 14h16M7 18h10"/>'),
  alignRight: glyph('<path d="M4 6h16M10 10h10M4 14h16M10 18h10"/>'),
  alignJustify: glyph('<path d="M4 6h16M4 10h16M4 14h16M4 18h16"/>'),
  veil: glyph(
    '<path d="M3 12s3.5-6 9-6 9 6 9 6-3.5 6-9 6-9-6-9-6z"/><path d="M9 12h.01M12 12h.01M15 12h.01" stroke-width="2.4"/>',
  ),
  clear: glyph('<path d="m7 21-4-4 11-11 7 7-8 8zM10 10l7 7M13 21h8"/>'),
  indent: glyph(
    '<path d="M4 5h16M12 10h8M12 14h8M4 19h16M4 9.5 8 12l-4 2.5z"/>',
  ),
  outdent: glyph(
    '<path d="M4 5h16M12 10h8M12 14h8M4 19h16M8 9.5 4 12l4 2.5z"/>',
  ),
  listBullet: glyph(
    '<path d="M9 6h11M9 12h11M9 18h11M4.5 6h.01M4.5 12h.01M4.5 18h.01" />',
  ),
  listNumber: glyph(
    '<path d="M10 6h10M10 12h10M10 18h10M4 5l1.5-1v4.5M4 13.5c0-1.5 3-1.5 3 0S4 15.5 4 17h3"/>',
  ),
  listTask: glyph(
    '<path d="M10 6h10M10 12h10M10 18h10M3.5 4.5h4v4h-4zM3.5 10.5h4v4h-4zM3.5 16.5h4v4h-4z"/>',
  ),
  moveUp: glyph('<path d="M12 19V5M6 11l6-6 6 6"/>'),
  moveDown: glyph('<path d="M12 5v14M6 13l6 6 6-6"/>'),
  rowAbove: tableGlyph("rowAbove"),
  rowBelow: tableGlyph("rowBelow"),
  columnLeft: tableGlyph("columnLeft"),
  columnRight: tableGlyph("columnRight"),
  deleteRow: tableGlyph("rowDelete"),
  deleteColumn: tableGlyph("columnDelete"),
  headerRow: tableGlyph("header"),
  deleteTable: tableGlyph("tableDelete"),
  trash: glyph(
    '<path d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3"/>',
  ),
  imageSize: glyph('<path d="M15 4h5v5M20 4l-6 6M9 20H4v-5M4 20l6-6"/>'),
  columns: glyph('<path d="M3 5h8v14H3zM13 5h8v14h-8z"/>'),
  caption: glyph('<path d="M4 4h16v11H4zM8 19h8"/>'),
  addColumn: glyph('<path d="M3 5h8v14H3zM15 12h6M18 9v6"/>'),
  removeColumn: glyph('<path d="M3 5h8v14H3zM15 12h6"/>'),
  ratio: glyph('<path d="M3 5h5v14H3zM11 5h10v14H11z"/>'),
  unwrap: glyph('<path d="M5 5h14M5 19h14M12 8v8M9 11l3-3 3 3M9 13l3 3 3-3"/>'),
  close: glyph('<path d="M6 6l12 12M18 6 6 18"/>'),
  check: glyph('<path d="m5 12.5 4.5 4.5L19 7"/>'),
  text: glyph('<path d="M5 6h14M12 6v13M9 19h6"/>'),
  heading: glyph('<path d="M6 4v16M18 4v16M6 12h12"/>'),
  quote: glyph(
    '<path d="M6 17c-1.5-1-2-2.600-2-4.500C4 9.500 6 7 9 6.500M16 17c-1.500-1-2-2.600-2-4.500 0-3 2-5.500 5-6"/>',
  ),
  codeBlock: glyph('<path d="M4 5h16v14H4zM9 10l-2 2 2 2M15 10l2 2-2 2"/>'),
  panelRight: glyph('<path d="M4 5h16v14H4zM15 5v14"/>'),
  headerShown: glyph(
    '<rect x="5" y="3" width="14" height="18" rx="2.5"/><path d="M5.7 3.7h12.6v5.8H5.7z" fill="currentColor" fill-opacity="0.4" stroke="none"/><path d="M5 9.5h14M8.5 13.5h7M8.5 16.5h5"/>',
  ),
  headerHidden: glyph(
    '<rect x="5" y="3" width="14" height="18" rx="2.5"/><path d="M8.5 7.5h7M8.5 10.5h7M8.5 13.5h7M8.5 16.5h5"/>',
  ),
  panelExpand: glyph('<path d="M8 3H3v5M16 3h5v5M8 21H3v-5M16 21h5v-5"/>'),
  panelCollapse: glyph('<path d="M3 8h5V3M21 8h-5V3M3 16h5v5M21 16h-5v5"/>'),
  moveBlockUp: glyph('<path d="M5 20h14M12 16V5M7 10l5-5 5 5"/>'),
  moveBlockDown: glyph('<path d="M5 4h14M12 8v11M7 14l5 5 5-5"/>'),
} as const;

export type IconName = keyof typeof icons;

export const tableIcons: readonly IconName[] = [
  "rowAbove",
  "rowBelow",
  "deleteRow",
  "columnLeft",
  "columnRight",
  "deleteColumn",
  "headerRow",
  "deleteTable",
];
