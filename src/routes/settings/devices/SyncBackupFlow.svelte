<script lang="ts">
  import { tick } from "svelte";
  import { syncStore } from "$runes";
  import Btn from "$lib/components/Places/ui/Btn.svelte";
  import Field from "$lib/components/Places/ui/Field.svelte";
  import Notice from "$lib/components/Places/ui/Notice.svelte";
  import Panel from "$lib/components/Places/ui/Panel.svelte";
  import { backupStepCopy } from "$lib/sync/view";

  interface Props {
    oncancel: () => void;
  }

  let { oncancel }: Props = $props();

  let backupPassword = $state("");
  let confirmPassword = $state("");
  let heading = $state<HTMLElement>();

  const step = $derived(syncStore.step);
  const busy = $derived(syncStore.phase === "backing-up");
  const mismatch = $derived(
    confirmPassword !== "" && confirmPassword !== backupPassword,
  );
  const canBackUp = $derived(
    backupPassword !== "" && confirmPassword === backupPassword && !busy,
  );
  const stepCopy = $derived(backupStepCopy(step));

  $effect(() => {
    void step.kind;
    void tick().then(() => heading?.focus());
  });

  async function handleBackUp() {
    const password = backupPassword;
    const started = await syncStore.createBackupAndStart(password);
    if (started) {
      backupPassword = "";
      confirmPassword = "";
    }
  }
</script>

<Panel
  role="group"
  aria-labelledby="sync-backup-heading"
  data-testid="sync-backup-flow"
>
  <div class="space-y-4">
    <div>
      <h3
        id="sync-backup-heading"
        bind:this={heading}
        tabindex="-1"
        class="font-sans text-[0.9rem] font-medium text-white/90 outline-none"
      >
        {#if step.kind === "wait-for-restart"}
          A restore is waiting
        {:else}
          Back up before you turn sync on
        {/if}
      </h3>
      {#if step.kind === "create"}
        <p class="nk-body mt-1">
          Sync changes your library on every linked device, so Nostuva first
          makes a password-protected backup and checks it by restoring it. You
          can always go back.
        </p>
      {/if}
      {#if stepCopy}
        <p class="mt-2 text-[0.8125rem] text-white/70">{stepCopy}</p>
      {/if}
    </div>

    {#if step.kind === "create"}
      <div class="space-y-3">
        <div>
          <label for="sync-backup-password" class="nk-body mb-1 block">
            Backup password
          </label>
          <Field
            id="sync-backup-password"
            type="password"
            autocomplete="new-password"
            label="Backup password"
            bind:value={backupPassword}
            disabled={busy}
            aria-describedby="sync-backup-help"
          />
          <p id="sync-backup-help" class="nk-meta mt-1">
            It protects the whole backup, protected spaces included. Nostuva
            can't recover it.
          </p>
        </div>
        <div>
          <label for="sync-backup-confirm" class="nk-body mb-1 block">
            Repeat the password
          </label>
          <Field
            id="sync-backup-confirm"
            type="password"
            autocomplete="new-password"
            label="Repeat the password"
            bind:value={confirmPassword}
            disabled={busy}
            aria-invalid={mismatch}
            aria-describedby={mismatch ? "sync-backup-mismatch" : undefined}
          />
          {#if mismatch}
            <p
              id="sync-backup-mismatch"
              class="mt-1 text-[0.8125rem] text-red-300"
            >
              The passwords don't match.
            </p>
          {/if}
        </div>
        <p class="nk-meta">
          Next you choose where to save it. Changes pause while it's made,
          longer for a large library.
        </p>
      </div>
    {/if}

    {#if syncStore.flowError}
      <Notice tone="error" role="alert">{syncStore.flowError}</Notice>
    {/if}

    <div class="flex flex-wrap items-center gap-3">
      {#if step.kind === "create"}
        <Btn kind="primary" onclick={handleBackUp} disabled={!canBackUp}>
          {syncStore.phase === "backing-up"
            ? "Backing up…"
            : "Choose where to save"}
        </Btn>
      {/if}
      <Btn kind="quiet" onclick={oncancel} disabled={busy}>
        {step.kind === "wait-for-restart" ? "Close" : "Cancel"}
      </Btn>
    </div>
  </div>
</Panel>
