import { protectedCopyFailure } from "$lib/commands/saveCopy";
import { notice } from "$lib/runes/activity.svelte";
import { errorDetails } from "$lib/utils/errorDetails";
import { UNDO_DURATION } from "./model";

export function notifySaveCopyFailure(failure: unknown, sealed: boolean) {
  const refusal = sealed ? protectedCopyFailure(failure) : undefined;
  if (refusal) notice.note(refusal, UNDO_DURATION);
  else
    notice.error(
      "Couldn't save a copy",
      sealed ? undefined : errorDetails(failure),
    );
}
