import type { Point } from "./shapeEditing";

const CORNERS = ["topLeft", "topRight", "bottomRight", "bottomLeft"] as const;
type Corner = (typeof CORNERS)[number];

export interface EditorGesture {
  editor: HTMLElement;
  handle: HTMLElement | null;
  corner: Corner | null;
  from: Point;
  to: Point;
  box: DOMRect;
}

const REPLAY_POINTER = 0x6e6b;

export function beginEditorGesture(
  target: Element,
  from: Point,
): EditorGesture | null {
  const editor = target.closest<HTMLElement>(".selectedEditor");
  if (!editor) return null;
  const handle = target.closest<HTMLElement>(".resizer");
  const corner = handle
    ? (CORNERS.find(name => handle.classList.contains(name)) ?? null)
    : null;
  if (handle && !corner) return null;
  return {
    editor,
    handle,
    corner,
    from,
    to: from,
    box: editor.getBoundingClientRect(),
  };
}

function cornerPoint(box: DOMRect, corner: Corner): Point {
  return {
    x: corner.endsWith("Left") ? box.left : box.right,
    y: corner.startsWith("top") ? box.top : box.bottom,
  };
}

function opposite(corner: Corner): Corner {
  return CORNERS[(CORNERS.indexOf(corner) + 2) % 4];
}

export function previewEditorGesture(gesture: EditorGesture, to: Point) {
  gesture.to = to;
  const dx = to.x - gesture.from.x;
  const dy = to.y - gesture.from.y;
  const style = gesture.editor.style;
  if (!gesture.corner) {
    style.transformOrigin = "";
    style.transform = `translate(${dx}px, ${dy}px)`;
    return style.transform;
  }
  const { box, corner } = gesture;
  const moving = cornerPoint(box, corner);
  const fixed = cornerPoint(box, opposite(corner));
  // pdf.js resizes a corner uniformly by the ratio of the new to the old diagonal
  const scale =
    Math.hypot(fixed.x - moving.x - dx, fixed.y - moving.y - dy) /
    Math.hypot(box.width, box.height);
  style.transformOrigin = `${fixed.x - box.left}px ${fixed.y - box.top}px`;
  style.transform = `scale(${scale})`;
  return style.transform;
}

export function clearEditorGesture(gesture: EditorGesture) {
  gesture.editor.style.transform = "";
  gesture.editor.style.transformOrigin = "";
}

function pointer(type: string, at: Point, buttons: number) {
  return new PointerEvent(type, {
    bubbles: true,
    cancelable: true,
    pointerId: REPLAY_POINTER,
    pointerType: "mouse",
    isPrimary: true,
    button: 0,
    buttons,
    clientX: at.x,
    clientY: at.y,
    screenX: at.x,
    screenY: at.y,
  });
}

export function isReplay(event: PointerEvent) {
  return event.pointerId === REPLAY_POINTER;
}

export function commitEditorGesture(gesture: EditorGesture) {
  clearEditorGesture(gesture);
  const target = gesture.handle ?? gesture.editor;
  target.dispatchEvent(pointer("pointerdown", gesture.from, 1));
  window.dispatchEvent(pointer("pointermove", gesture.to, 1));
  window.dispatchEvent(pointer("pointerup", gesture.to, 0));
}
