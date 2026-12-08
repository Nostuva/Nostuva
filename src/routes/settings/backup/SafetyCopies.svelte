<script lang="ts">
  import { onMount } from "svelte";
  import {
    listSyncSnapshots,
    restoreSyncSnapshot,
    type SyncSnapshot,
  } from "$commands";
  import { notice } from "$runes";
  import { errorDetails } from "$lib/utils";
  import { formatDateTime } from "$lib/utils/formatDateTime";
  import Btn from "$lib/components/Places/ui/Btn.svelte";
  import Group from "$lib/components/Places/ui/Group.svelte";
  import { snapshotTitle } from "$lib/sync/view";

  let snapshots = $state<SyncSnapshot[]>([]);
  let confirming = $state<string | null>(null);
  let removeDevice = $state(false);
  let restoring = $state(false);

  onMount(() => {
    void load();
  });

  async function load() {
    try {
      snapshots = await listSyncSnapshots();
    } catch {
      snapshots = [];
    }
  }

  function ask(id: string) {
    confirming = id;
    removeDevice = false;
  }

  async function restore(snapshot: SyncSnapshot) {
    restoring = true;
    try {
      await restoreSyncSnapshot(snapshot.id, removeDevice);
      confirming = null;
      notice.silent(
        "Safety copy ready to restore",
        "Close the app fully and reopen it to restore.",
      );
      window.dispatchEvent(new Event("restore-pending"));
    } catch (error) {
      notice.error("Couldn't restore the safety copy", errorDetails(error));
    } finally {
      restoring = false;
    }
  }
</script>

<Group
  title="Safety copies"
  note="Before this device first syncs with another one, it keeps a copy of its library for 30 days. A copy is for recovery: restoring it doesn't undo a sync on your other devices."
>
  <div data-testid="safety-copies">
    {#each snapshots as snapshot (snapshot.id)}
      <div class="py-3">
        <div class="flex items-center justify-between gap-3">
          <div class="min-w-0">
            <p class="text-[0.9rem] text-white/90">
              {snapshotTitle(snapshot)}
            </p>
            <p class="nk-meta">
              Kept until {formatDateTime(snapshot.expiresAt, {
                year: "always",
              })}
            </p>
          </div>
          {#if confirming !== snapshot.id}
            <Btn onclick={() => ask(snapshot.id)}>Restore…</Btn>
          {/if}
        </div>
        {#if confirming === snapshot.id}
          <div class="mt-3 space-y-3" role="group" aria-label="Restore">
            <p class="nk-body">
              When the app reopens, this copy replaces your library. Sync turns
              off. What changed on this device since then is kept only in the
              app's private folder.
            </p>
            <label
              class="flex min-h-11 items-start gap-3 text-[0.875rem] text-white/80"
            >
              <input
                type="checkbox"
                bind:checked={removeDevice}
                class="mt-0.5 size-4 rounded border-white/20 accent-(--nk-cyan)"
              />
              Also remove {snapshot.deviceName} from your devices
            </label>
            <div class="flex gap-3">
              <Btn kind="quiet" onclick={() => (confirming = null)}>Cancel</Btn>
              <Btn
                kind="primary"
                disabled={restoring}
                onclick={() => restore(snapshot)}
              >
                {restoring ? "Preparing…" : "Restore when the app reopens"}
              </Btn>
            </div>
          </div>
        {/if}
      </div>
    {:else}
      <p class="nk-body py-3">No safety copies yet.</p>
    {/each}
  </div>
</Group>
