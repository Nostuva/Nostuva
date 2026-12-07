import { calendar, fileDocument, link, microphone, play } from "$icons";

const TYPE_ICONS: Record<string, string> = {
  video: play,
  link,
  voice: microphone,
  counter: calendar,
};

export function trashTypeIcon(type: string): string {
  return TYPE_ICONS[type] ?? fileDocument;
}
