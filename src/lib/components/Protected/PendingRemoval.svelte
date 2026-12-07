<script lang="ts">
  import { onMount } from "svelte";
  import { invalidate } from "$app/navigation";
  import BottomSheet from "$lib/components/BottomSheet.svelte";
  import { useLayer } from "$lib/runes/layers.svelte";
  import { resumeRemoval } from "$lib/commands/removalJournal";
  import { notice } from "$lib/runes/activity.svelte";
  import {
    finishRemovalLater,
    offerRecovery,
    refreshRestoringQuietly,
    removalAsked,
    unfinishedRemovals,
  } from "$lib/runes/restoring.svelte";

  let password = $state("");
  let failure = $state("");
  let busy = $state(false);

  const current = $derived(removalAsked());
  const open = $derived(!!current && unfinishedRemovals.asking);
  const name = $derived(current?.name?.trim() || "this space");
  const message = $derived(
    !current
      ? ""
      : !current.spaceId
        ? "Deleting a protected space isn't finished. Enter its password to finish it."
        : current.remaining > 0
          ? `Removing protection from ${name} isn't finished. ${current.remaining} ${current.remaining === 1 ? "file is" : "files are"} still being restored.`
          : `Removing protection from ${name} isn't finished. Enter the old password to finish it.`,
  );

  useLayer("modal", () => open, later);

  onMount(() => {
    void refreshRestoringQuietly();
  });

  function later() {
    password = "";
    failure = "";
    finishRemovalLater();
  }

  async function resume() {
    if (!current || busy) return;
    if (!password) {
      failure = "Enter the space's old password";
      return;
    }
    busy = true;
    failure = "";
    const finished = name;
    try {
      const resumed = await resumeRemoval(current.vaultSpaceId, password);
      password = "";
      if (resumed.survivors > 0) {
        offerRecovery(current.vaultSpaceId, resumed.survivors);
        finishRemovalLater();
      } else if (resumed.finished)
        notice.note(
          current.spaceId
            ? `${finished} is fully restored`
            : "The space is deleted",
        );
      else if (resumed.remaining > 0)
        failure = `${resumed.remaining} files are still waiting. Free some space and try again.`;
      else
        failure =
          "Every file is back. The last clean-up didn't finish. Try again in a moment.";
    } catch (error) {
      failure = error instanceof Error ? error.message : String(error);
    } finally {
      busy = false;
      await refreshRestoringQuietly();
      await invalidate("memories:list");
    }
  }
</script>

<BottomSheet
  {open}
  onClose={later}
  title="Finish removing protection"
  presentation="sheet"
>
  <form
    aria-label="Finish removing protection"
    class="flex flex-col gap-4 p-5"
    onsubmit={event => {
      event.preventDefault();
      void resume();
    }}
  >
    <p class="text-sm text-white/65">{message}</p>
    <label class="flex flex-col gap-2 text-sm text-white/70">
      Old password
      <input
        type="password"
        bind:value={password}
        autocomplete="current-password"
        aria-label="Old password"
        disabled={busy}
        class="min-h-11 rounded-lg border border-white/15 bg-white/5 px-3 text-white outline-none focus:border-(--nk-cyan)"
      />
    </label>
    {#if failure}<p role="alert" class="text-sm text-red-300">{failure}</p>{/if}
    <div class="flex justify-end gap-3">
      <button
        type="button"
        onclick={later}
        class="min-h-11 rounded-full border border-white/15 px-4 text-sm text-white/70"
        >Later</button
      >
      <button
        type="submit"
        disabled={busy}
        class="min-h-11 rounded-full bg-(--nk-cyan) px-4 text-sm font-medium text-zinc-950 disabled:opacity-40"
        >{busy ? "Restoring…" : "Continue"}</button
      >
    </div>
  </form>
</BottomSheet>
