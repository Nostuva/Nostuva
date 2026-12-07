import { goto, invalidate } from "$app/navigation";
import { conflictStore } from "$lib/runes/conflicts.svelte";
import { notice } from "$lib/runes/activity.svelte";
import { sessionSpaceMemoryIds, sessionSpaces } from "$lib/runes/spaces.svelte";
import { voiceRecorder } from "$lib/runes/voiceRecorder.svelte";
import { wipeProtectedMedia } from "$lib/utils/protectedMedia";
import { offerRecovery } from "$lib/runes/restoring.svelte";

export async function forgetRetiredSpaces(
  spaceIds: readonly string[],
  currentPath: string,
): Promise<void> {
  const open = spaceIds.filter(id => sessionSpaces.has(id));
  if (open.length === 0) return;
  wipeProtectedMedia();
  for (const id of open) {
    sessionSpaces.delete(id);
    sessionSpaceMemoryIds.delete(id);
    voiceRecorder.forgetSealed(id);
  }
  conflictStore.forget();
  await invalidate("spaces:list");
  notice.note("Protection was removed on another device");
  if (open.some(id => currentPath.startsWith(`/vault/${id}`))) await goto("/");
}

export interface RetiredMatch {
  spaceId: string | null;
  slug: string | null;
  name: string | null;
  moved: number;
  vaultSpaceId: string;
  waiting: number;
}

export function retiredMatchNotice(found: RetiredMatch): {
  title: string;
  link: { label: string; href: string } | null;
} {
  const name = found.name?.trim() || "this space";
  const title =
    found.moved > 0
      ? `${found.moved} ${found.moved === 1 ? "change" : "changes"} from this device were added to ${name}`
      : "This space is no longer protected";
  const link = found.slug
    ? { label: "Open", href: `/spaces/${found.slug}` }
    : null;
  return { title, link };
}

export function showRetiredMatch(found: RetiredMatch): void {
  if (found.waiting > 0) {
    offerRecovery(found.vaultSpaceId, found.waiting);
    return;
  }
  const { title, link } = retiredMatchNotice(found);
  if (link) notice.linked(title, link, 8000);
  else notice.note(title);
}
