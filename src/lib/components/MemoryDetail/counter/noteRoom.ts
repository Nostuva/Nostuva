export const BOX_KEYBOARD_GAP = 12;

export interface NoteRoomInput {
  visibleBottom: number;
  boxTop: number;
}

export function noteBoxRoom({ visibleBottom, boxTop }: NoteRoomInput): number {
  return Math.max(0, visibleBottom - boxTop - BOX_KEYBOARD_GAP);
}
