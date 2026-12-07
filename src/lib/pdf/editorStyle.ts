import type { EditorTool, StyleOf } from "./styleModel";

export const EditorParam = {
  FREETEXT_SIZE: 11,
  FREETEXT_COLOR: 12,
  INK_COLOR: 21,
  INK_THICKNESS: 22,
  INK_OPACITY: 23,
  HIGHLIGHT_COLOR: 31,
} as const;

type Param = readonly [type: number, value: number | string];

export interface EditorStyleHost {
  hasSelection: boolean;
  firstSelectedEditor?: {
    propertiesToUpdate?: readonly (readonly [number, unknown])[];
    constructor: {
      updateDefaultParams?: (type: number, value: unknown) => void;
    };
  };
  updateParams(type: number, value: unknown): void;
  getEditor?(id: string): unknown;
  setSelected?(editor: unknown): void;
  unselectAll?(): void;
  endCurrentEditing?(): void;
  currentLayer?: { pageIndex: number } | null;
  getEditors?(pageIndex: number): Iterable<unknown>;
}

export function editorParams<K extends EditorTool>(
  tool: K,
  patch: Partial<StyleOf[K]>,
): Param[] {
  const text = patch as Partial<StyleOf["text"]>;
  const pen = patch as Partial<StyleOf["pen"]>;
  const mark = patch as Partial<StyleOf["highlight"]>;
  const params: Param[] = [];
  if (tool === "text") {
    if (text.size !== undefined)
      params.push([EditorParam.FREETEXT_SIZE, text.size]);
    if (text.color !== undefined)
      params.push([EditorParam.FREETEXT_COLOR, text.color]);
  } else if (tool === "pen") {
    if (pen.thickness !== undefined)
      params.push([EditorParam.INK_THICKNESS, pen.thickness]);
    if (pen.color !== undefined)
      params.push([EditorParam.INK_COLOR, pen.color]);
    if (pen.opacity !== undefined)
      params.push([EditorParam.INK_OPACITY, pen.opacity]);
  } else if (mark.color !== undefined) {
    params.push([EditorParam.HIGHLIGHT_COLOR, mark.color]);
  }
  return params;
}

export function styleFromEditorParams(
  tool: EditorTool,
  details: readonly (readonly [number, unknown])[],
): Partial<StyleOf[EditorTool]> {
  const value = (type: number) => details.find(([t]) => t === type)?.[1];
  const number = (type: number) => {
    const v = value(type);
    return typeof v === "number" ? v : undefined;
  };
  const text = (type: number) => {
    const v = value(type);
    return typeof v === "string" ? v : undefined;
  };
  const pick = <T extends object>(fields: T): Partial<T> =>
    Object.fromEntries(
      Object.entries(fields).filter(([, v]) => v !== undefined),
    ) as Partial<T>;
  if (tool === "text")
    return pick({
      size: number(EditorParam.FREETEXT_SIZE),
      color: text(EditorParam.FREETEXT_COLOR),
    });
  if (tool === "pen")
    return pick({
      thickness: number(EditorParam.INK_THICKNESS),
      color: text(EditorParam.INK_COLOR),
      opacity: number(EditorParam.INK_OPACITY),
    });
  return pick({ color: text(EditorParam.HIGHLIGHT_COLOR) });
}

export function pushEditorStyle<K extends EditorTool>(
  host: EditorStyleHost,
  tool: K,
  patch: Partial<StyleOf[K]>,
  target?: unknown,
) {
  const current = host.hasSelection ? host.firstSelectedEditor : undefined;
  const retarget = target !== undefined && target !== current;
  if (retarget && target && host.setSelected) host.setSelected(target);
  const selected = retarget
    ? (target as EditorStyleHost["firstSelectedEditor"] | null)
    : current;
  for (const [type, value] of editorParams(tool, patch)) {
    if (!(retarget && !target && current)) host.updateParams(type, value);
    (selected ?? current)?.constructor.updateDefaultParams?.(type, value);
  }
  if (retarget && target) {
    if (current && host.setSelected) host.setSelected(current);
    else if (!current) host.unselectAll?.();
  }
}
