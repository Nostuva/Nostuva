<script lang="ts">
  import { invalidate } from "$app/navigation";
  import BottomSheet from "$lib/components/BottomSheet.svelte";
  import { useLayer } from "$lib/runes/layers.svelte";
  import { notice } from "$lib/runes/activity.svelte";
  import {
    deletedSpaceSurvivors,
    recoverDeletedSpace,
    type SurvivorItem,
  } from "$lib/commands/removalJournal";
  import {
    deletedRecovery,
    offerRecovery,
    recoveryLater,
    refreshRestoringQuietly,
  } from "$lib/runes/restoring.svelte";

  let password = $state("");
  let survivors = $state<SurvivorItem[] | null>(null);
  let failure = $state("");
  let busy = $state(false);

  const current = $derived(deletedRecovery.offers[0]);
  const open = $derived(!!current && deletedRecovery.asking);
  const count = $derived(survivors?.length ?? current?.waiting ?? 0);
  const memories = $derived(count === 1 ? "memory" : "memories");
  const message = $derived(
    `This space was deleted on another device. ${count} ${memories} changed on this device before that ${count === 1 ? "is" : "are"} still here, protected. Choose what happens to ${count === 1 ? "it" : "them"}.`,
  );

  useLayer("modal", () => open, close);

  function close() {
    recoveryLater();
    reset();
  }

  function reset() {
    password = "";
    survivors = null;
    failure = "";
  }

  async function show() {
    if (!current || busy) return;
    if (!password) {
      failure = "Enter the space's old password";
      return;
    }
    busy = true;
    failure = "";
    try {
      survivors = await deletedSpaceSurvivors(current.vaultSpaceId, password);
    } catch (error) {
      failure = error instanceof Error ? error.message : String(error);
    } finally {
      busy = false;
    }
  }

  async function settle(keep: boolean) {
    if (!current || !survivors || busy) return;
    busy = true;
    failure = "";
    const vaultSpaceId = current.vaultSpaceId;
    try {
      const settled = await recoverDeletedSpace(
        vaultSpaceId,
        password,
        keep,
        survivors.map(survivor => survivor.versionId),
      );
      notice.note(
        keep
          ? `${count} ${memories} moved to the library`
          : `${count} ${memories} deleted`,
      );
      offerRecovery(vaultSpaceId, settled.survivors);
      reset();
      await Promise.all([
        invalidate("memories:list"),
        refreshRestoringQuietly(),
      ]);
    } catch (error) {
      failure = error instanceof Error ? error.message : String(error);
      survivors = await deletedSpaceSurvivors(vaultSpaceId, password).catch(
        () => survivors,
      );
    } finally {
      busy = false;
    }
  }
</script>

<BottomSheet
  {open}
  onClose={close}
  title="A deleted space"
  presentation="sheet"
>
  <div
    aria-label="A deleted space"
    class="flex flex-col gap-4 p-5"
    role="group"
  >
    <p class="text-sm text-white/65">{message}</p>
    {#if survivors}
      <ul class="flex flex-col gap-1 text-sm text-white/80">
        {#each survivors as survivor (survivor.versionId)}
          <li>{survivor.title?.trim() || survivor.kind}</li>
        {/each}
      </ul>
    {:else}
      <form
        class="flex flex-col gap-2"
        onsubmit={event => {
          event.preventDefault();
          void show();
        }}
      >
        <input
          type="password"
          bind:value={password}
          autocomplete="current-password"
          aria-label="Old password"
          placeholder="Old password"
          disabled={busy}
          class="min-h-11 rounded-lg border border-white/15 bg-white/5 px-3 text-white outline-none focus:border-(--nk-cyan)"
        />
      </form>
    {/if}
    {#if failure}<p role="alert" class="text-sm text-red-300">{failure}</p>{/if}
    <div class="flex flex-wrap justify-end gap-3">
      <button
        type="button"
        onclick={close}
        class="min-h-11 rounded-full border border-white/15 px-4 text-sm text-white/70"
        >Later</button
      >
      {#if survivors}
        <button
          type="button"
          disabled={busy}
          onclick={() => settle(false)}
          class="min-h-11 rounded-full border border-red-300/40 px-4 text-sm text-red-200"
          >Delete {count} {memories}</button
        >
        <button
          type="button"
          disabled={busy}
          onclick={() => settle(true)}
          class="min-h-11 rounded-full bg-(--nk-cyan) px-4 text-sm font-medium text-zinc-950 disabled:opacity-40"
          >Move to library</button
        >
      {:else}
        <button
          type="button"
          disabled={busy}
          onclick={show}
          class="min-h-11 rounded-full bg-(--nk-cyan) px-4 text-sm font-medium text-zinc-950 disabled:opacity-40"
          >Show them</button
        >
      {/if}
    </div>
  </div>
</BottomSheet>
