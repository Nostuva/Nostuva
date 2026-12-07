import { verifyLockedPassword } from "$lib/commands";
import { sessionSpaces } from "$runes";
import type { ProtectedSessionSummary } from "$lib/types";
import { onDestroy } from "svelte";

function passwordFeedback(error: unknown): string {
  if (
    typeof error === "string" &&
    /^(?:Invalid password(?: \(\d+ attempts? remaining\))?\.?|Too many failed attempts\. Retry in (?:\d+s|3 minutes)\.)$/.test(
      error,
    )
  )
    return error;
  return "Couldn’t verify the password.";
}

/**
 * Factory for the `**` locked-space password mode used by SearchBar.
 *
 * PURPOSE: full session unlock for browsing a protected space. The unlock only
 * fills an in-memory projection in Rust; nothing readable is written back to
 * disk. The add flow uses `resolveLockedSpacesByPassword` +
 * `addMemoriesToLockedSpace` from `$lib/db` instead.
 *
 * Call once inside a component's `<script>` and pass two callbacks:
 *   - `onSuccess(space)` — called after the session unlock succeeds (e.g. open the space)
 *   - `clearDraft(draft)` — clears the rejected draft after a brief delay
 */
export function createLockedSpaceAuth(opts: {
  onSuccess: (space: ProtectedSessionSummary) => void;
  clearDraft: (draft: string) => void;
}) {
  let loading = $state(false);
  let message = $state("");
  let draftTimer: ReturnType<typeof setTimeout> | undefined;
  let feedbackRevision = 0;

  onDestroy(() => clearTimeout(draftTimer));

  function clearFeedback() {
    message = "";
  }

  function dismissFeedback() {
    feedbackRevision++;
    clearTimeout(draftTimer);
    clearFeedback();
  }

  async function trySubmit(draft: string) {
    const password = draft.slice(2).trim();
    if (!password || loading) return;

    clearTimeout(draftTimer);
    const revision = ++feedbackRevision;
    loading = true;
    clearFeedback();
    try {
      const space = await verifyLockedPassword(password);
      if (space) {
        sessionSpaces.set(space.space_id, space.slug);
        opts.onSuccess(space);
      } else {
        opts.clearDraft(draft);
      }
    } catch (error) {
      if (revision !== feedbackRevision) return;
      message = passwordFeedback(error);
      draftTimer = setTimeout(() => opts.clearDraft(draft), 1200);
    } finally {
      loading = false;
    }
  }

  return {
    get loading() {
      return loading;
    },
    get error() {
      return message !== "";
    },
    get message() {
      return message;
    },
    clearFeedback,
    dismissFeedback,
    trySubmit,
  };
}
