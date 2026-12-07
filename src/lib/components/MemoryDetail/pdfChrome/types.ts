import type { StyleOf, StyleTool } from "$lib/pdf/styleModel";

export type ChromeTool = "none" | "text" | "pen" | "highlight" | "shape";
export type ChromeShapeType = "rect" | "ellipse" | "arrow" | "line";
export type ChromeVersion = "annotated" | "original";
export type ChromeStatus =
  "idle" | "saving" | "saved" | "failed" | "stale" | "hidden" | "unavailable";

export interface ChromeSelection {
  readonly kind: "shape" | "text" | "pen" | "highlight" | null;
  delete(): void;
  deselect(): void;
}

export interface PdfChromeApi {
  readonly title: string;
  readonly backHref: string;
  readonly hasBack: boolean;
  onBack(event: MouseEvent): void;
  readonly hasPin: boolean;
  readonly pinned: boolean;
  readonly pinning: boolean;
  onPin(): void;
  readonly hasInfo: boolean;
  readonly infoOpen: boolean;
  onInfo(): void;

  readonly page: number;
  readonly pages: number;
  openPages(): void;
  readonly pagesOpen: boolean;
  goToPage(page: number): void;

  readonly zoomPercent: number;
  readonly zoomed: boolean;
  zoomIn(): void;
  zoomOut(): void;
  zoomFit(): void;

  readonly loading: boolean;
  readonly readOnly: boolean;
  readonly busy: boolean;

  readonly tool: ChromeTool;
  arm(tool: ChromeTool): void;
  readonly shapeType: ChromeShapeType;
  setShapeType(type: ChromeShapeType): void;

  readonly canUndo: boolean;
  readonly canRedo: boolean;
  step(direction: "undo" | "redo"): void;

  readonly styleKind: StyleTool;
  readonly shownStyle: StyleOf[StyleTool];
  readonly arrowStyle: boolean;
  applyStyle(patch: Partial<StyleOf[StyleTool]>, final?: boolean): void;
  commitStyle(): void;
  styleOf(tool: StyleTool): StyleOf[StyleTool];

  readonly selection: ChromeSelection;

  readonly version: ChromeVersion;
  readonly hasAnnotations: boolean;
  readonly versionLocked: boolean;
  showVersion(version: ChromeVersion): void;
  openExport(): void;
  readonly exportDisabled: boolean;
  readonly exportLabel: string;

  readonly status: ChromeStatus;
  retry(): void;
  reopen(): void;
}
