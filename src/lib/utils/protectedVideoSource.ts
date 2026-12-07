import { sessionMediaUrl } from "$lib/commands/protectedSpaces";

export interface ProtectedVideoTarget {
  spaceId: string;
  epoch: number;
  mediaId: string;
}

export async function loadProtectedVideoSource(target: ProtectedVideoTarget) {
  const src = await sessionMediaUrl(
    target.spaceId,
    target.mediaId,
    target.epoch,
  );
  return { src, release() {} };
}
