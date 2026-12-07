<script lang="ts">
  import { syncStore } from "$runes";
  import Notice from "$lib/components/Places/ui/Notice.svelte";
  import SavedMark from "$lib/settings/SavedMark.svelte";
  import { saveFeedback } from "$lib/settings/saveFeedback.svelte";
  import { RUN_YOUR_OWN_RELAY_URL } from "$lib/sync/view";

  const SETTING_ID = "sync-relay";

  let draft = $state("");
  let editing = $state(false);

  const shown = $derived(editing ? draft : syncStore.relayUrl);
  const saving = $derived(syncStore.phase === "saving-relay");
  const unchanged = $derived(shown.trim() === syncStore.relayUrl);
  const hasRelay = $derived(syncStore.relayUrl !== "");

  function handleInput(event: Event) {
    draft = (event.currentTarget as HTMLInputElement).value;
    editing = true;
  }

  function commit(url: string) {
    return saveFeedback.track(SETTING_ID, async () => {
      const saved = await syncStore.saveRelay(url);
      if (saved) editing = false;
      return saved;
    });
  }

  async function handleCommit() {
    if (unchanged) {
      editing = false;
      syncStore.clearRelayError();
      return;
    }
    await commit(draft);
  }
</script>

<details class="group -mx-3 rounded-(--nk-radius-inner)">
  <summary
    class="flex min-h-12 cursor-pointer list-none items-center justify-between rounded-(--nk-radius-inner) px-3 py-3 text-[0.9rem] font-medium text-white/90 focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-(--nk-cyan) [&::-webkit-details-marker]:hidden"
  >
    <span>Advanced</span>
    <span class="nk-meta group-open:hidden">Relay</span>
  </summary>
  <div class="space-y-3 px-3 pb-3">
    <div>
      <div class="flex items-center justify-between gap-3">
        <label for="sync-relay-url" class="nk-body block">Relay server</label>
        <SavedMark id={SETTING_ID} />
      </div>
      <input
        id="sync-relay-url"
        type="url"
        inputmode="url"
        autocomplete="off"
        autocapitalize="off"
        spellcheck={false}
        value={shown}
        oninput={handleInput}
        onchange={handleCommit}
        disabled={saving}
        aria-describedby="sync-relay-help"
        aria-invalid={syncStore.relayError !== null}
        class="mt-1 min-h-11 w-full rounded-(--nk-radius-inner) border border-white/10 bg-white/5 px-3 font-mono text-[0.8125rem] text-white/90 transition-colors outline-none placeholder:text-white/50 focus:border-(--nk-cyan) pointer-coarse:min-h-11"
      />
      <p id="sync-relay-help" class="nk-meta mt-1">
        {hasRelay
          ? "Devices on different networks reach each other through this relay. It only passes along encrypted traffic."
          : "No relay: devices sync when they're on the same network. A relay you run lets them reach each other from anywhere."}
        <a href={RUN_YOUR_OWN_RELAY_URL} class="text-(--nk-cyan) underline"
          >Run your own relay</a
        >
      </p>
    </div>
    {#if syncStore.relayError}
      <Notice tone="error" role="alert">{syncStore.relayError}</Notice>
    {/if}
  </div>
</details>
