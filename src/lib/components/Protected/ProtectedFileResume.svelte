<script lang="ts">
  import { protectedFilePick } from "$lib/runes/protectedFilePick.svelte";
  import { useLayer } from "$lib/runes/layers.svelte";
  import BottomSheet from "$lib/components/BottomSheet.svelte";

  const pending = $derived(protectedFilePick.pending);
  let password = $state("");
  let failure = $state("");
  let busy = $state(false);

  useLayer(
    "modal",
    () => !!pending && pending.epoch === undefined,
    () => protectedFilePick.dismiss(),
  );

  async function resume() {
    if (!password || busy) return;
    busy = true;
    failure = "";
    const entered = password;
    password = "";
    try {
      await protectedFilePick.resume(entered);
    } catch (error) {
      failure =
        error instanceof Error
          ? error.message
          : "Password not recognised. Try again.";
    } finally {
      busy = false;
    }
  }
</script>

<BottomSheet
  open={!!pending && pending.epoch === undefined}
  onClose={() => protectedFilePick.dismiss()}
  title="Unlock to add files"
  presentation="sheet"
>
  <form
    class="flex flex-col gap-4 p-5"
    onsubmit={event => {
      event.preventDefault();
      void resume();
    }}
  >
    <p class="text-sm text-white/65">
      The space locked while you chose files. Unlock it again to finish adding
      them. Unsaved edits weren't kept.
    </p>
    <label class="flex flex-col gap-2 text-sm text-white/70">
      Password
      <input
        type="password"
        bind:value={password}
        autocomplete="off"
        aria-label="Space password"
        disabled={busy}
        class="min-h-11 rounded-lg border border-white/15 bg-white/5 px-3 text-white outline-none focus:border-(--nk-cyan)"
      />
    </label>
    {#if failure}<p role="alert" class="text-sm text-red-300">{failure}</p>{/if}
    <div class="flex justify-end gap-3">
      <button
        type="button"
        onclick={() => protectedFilePick.dismiss()}
        class="min-h-11 rounded-full border border-white/15 px-4 text-sm text-white/70"
        >Cancel</button
      >
      <button
        type="submit"
        disabled={busy || !password}
        class="min-h-11 rounded-full bg-(--nk-cyan) px-4 text-sm font-medium text-zinc-950 disabled:opacity-40"
        >{busy ? "Unlocking…" : "Unlock and continue"}</button
      >
    </div>
  </form>
</BottomSheet>
