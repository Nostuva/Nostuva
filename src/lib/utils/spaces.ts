import { error } from "@tauri-apps/plugin-log";
import { attachmentUrl } from "./attachmentUrl";

export type SpaceLike = {
  id?: string;
  slug: string;
  name?: string | null;
  icon?: string | null;
  image_attachment_id?: string | null;
};

function logMissingSpace(functionName: string): void {
  error(`${functionName} called without a space value`);
}

export function getSpaceLabel(space?: SpaceLike): string {
  if (!space) {
    logMissingSpace("getSpaceLabel");
    return "";
  }

  return space.name?.trim() || "Untitled space";
}

export function getSpaceInitial(space?: SpaceLike): string {
  if (!space) {
    logMissingSpace("getSpaceInitial");
    return "S";
  }

  return getSpaceLabel(space).charAt(0).toUpperCase() || "S";
}

export function spaceGlyph(space: SpaceLike): string {
  return space.icon?.trim() || getSpaceInitial(space);
}

export function getSpaceImageUrl(space?: SpaceLike): string | null {
  if (!space) {
    logMissingSpace("getSpaceImageUrl");
    return null;
  }

  return space.image_attachment_id
    ? attachmentUrl(space.image_attachment_id)
    : null;
}
