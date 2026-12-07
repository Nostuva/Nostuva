<script lang="ts">
  import { onMount } from "svelte";
  import { formatDateTime } from "$lib/utils/formatDateTime";
  import { Icon, Switch } from "$components";
  import Btn from "$lib/components/Places/ui/Btn.svelte";
  import Group from "$lib/components/Places/ui/Group.svelte";
  import Row from "$lib/components/Places/ui/Row.svelte";
  import { lock } from "$icons";
  import { syncStore } from "$runes";
  import {
    noteDeviceFocus,
    noteSync,
  } from "$lib/components/Places/fx/signals.svelte";
  import type { SyncSecretsStatus } from "$commands";
  import { canStartSync } from "$lib/sync/secretsCopy";
  import {
    BOTH_APPS_OPEN_NOTE,
    CONFLICTS_ROUTE,
    formatRelativeTime,
    isSyncRunning,
    PROTECTED_SPACES_NOTE,
    syncProgressView,
    syncView,
    type SyncTone,
  } from "$lib/sync/view";
  import Notice from "$lib/components/Places/ui/Notice.svelte";
  import SyncBackupFlow from "./SyncBackupFlow.svelte";
  import SyncKeyringNotice from "./SyncKeyringNotice.svelte";
  import SyncRelayField from "./SyncRelayField.svelte";
  import SyncSecretsRecovery from "./SyncSecretsRecovery.svelte";

  const RELATIVE_TIME_REFRESH_MS = 30_000;

  const TONE_DOT: Record<SyncTone, string> = {
    off: "bg-white/30",
    busy: "bg-(--nk-cyan) motion-safe:animate-pulse",
    good: "bg-green-400",
    warn: "bg-white/60",
    bad: "bg-red-400",
  };

  interface Props {
    secretsStatus: SyncSecretsStatus;
    onsecretsrecovered: () => void | Promise<void>;
  }

  let { secretsStatus, onsecretsrecovered }: Props = $props();

  let now = $state(Date.now());
  let switchWrap = $state<HTMLElement>();

  const status = $derived(syncStore.status);
  const view = $derived(syncView(status, syncStore.relayUrl !== ""));
  const progress = $derived(syncProgressView(status));
  const running = $derived(isSyncRunning(status));
  const switching = $derived(
    syncStore.phase === "starting" || syncStore.phase === "stopping",
  );
  const secretsReady = $derived(canStartSync(secretsStatus));
  const lastSynced = $derived(
    status.lastSyncedAt
      ? formatRelativeTime(status.lastSyncedAt, now)
      : "Not yet",
  );
  const conflictLabel = $derived(
    `${status.conflictCount} ${status.conflictCount === 1 ? "conflict needs" : "conflicts need"} your choice`,
  );

  onMount(() => {
    const timer = setInterval(() => {
      now = Date.now();
    }, RELATIVE_TIME_REFRESH_MS);
    return () => clearInterval(timer);
  });

  function syncNow() {
    noteSync();
    return syncStore.syncNow();
  }

  async function handleSwitch() {
    if (running) {
      await syncStore.stop();
    } else if (syncStore.enableOpen) {
      syncStore.cancelEnable();
    } else {
      await syncStore.requestEnable();
    }
  }

  function handleCancelFlow() {
    syncStore.cancelEnable();
    switchWrap?.querySelector<HTMLElement>("[role=switch]")?.focus();
  }
</script>

<Group title="Sync">
  {#if secretsStatus === "store_unavailable"}
    <div class="py-3"><SyncKeyringNotice /></div>
  {:else if secretsStatus === "needs_seed"}
    <div class="py-3">
      <SyncSecretsRecovery onrecovered={onsecretsrecovered} />
    </div>
  {/if}

  <div data-testid="sync-section">
    <Row id="sync-switch" title="Sync" note={BOTH_APPS_OPEN_NOTE}>
      {#snippet control({ labelledby, describedby })}
        <div bind:this={switchWrap}>
          <Switch
            checked={running}
            disabled={switching || !secretsReady}
            busy={switching}
            {labelledby}
            {describedby}
            onchange={handleSwitch}
          />
        </div>
      {/snippet}
    </Row>

    {#if syncStore.enableOpen && !running}
      <div class="py-3">
        <SyncBackupFlow oncancel={handleCancelFlow} />
      </div>
    {/if}

    <div class="py-3">
      <div class="flex items-center justify-between gap-3">
        <div class="flex min-w-0 items-center gap-2.5">
          <span
            class={["size-2.5 shrink-0 rounded-full", TONE_DOT[view.tone]]}
            aria-hidden="true"
          ></span>
          <p
            class="text-[0.9rem] font-medium text-white/90"
            role="status"
            data-testid="sync-state"
            data-state={status.state}
          >
            {view.headline}
          </p>
        </div>
        {#if view.canSyncNow}
          <Btn onclick={syncNow}>Sync now</Btn>
        {:else if view.canRetry}
          <Btn onclick={syncNow}>Try again</Btn>
        {/if}
      </div>

      {#if view.tone === "bad" && view.detail}
        <div class="mt-3">
          <Notice tone="error" role="alert">{view.detail}</Notice>
        </div>
      {:else if view.detail}
        <p class="nk-body mt-2">{view.detail}</p>
      {/if}

      {#if progress}
        <div
          class="mt-3 h-1.5 overflow-hidden rounded-full bg-white/10"
          role="progressbar"
          aria-label="Sync progress"
          aria-valuemin={0}
          aria-valuemax={progress.total}
          aria-valuenow={progress.done}
          aria-valuetext={`${progress.done} of ${progress.total} changes saved`}
        >
          <div
            class="h-full rounded-full bg-(--nk-cyan)/70 transition-[width] duration-200 motion-reduce:transition-none"
            style="width: {progress.percent}%"
          ></div>
        </div>
      {/if}

      <dl class="mt-4 grid grid-cols-3 gap-3">
        <div class="flex flex-col-reverse">
          <dt class="nk-meta">Waiting to send</dt>
          <dd class="text-lg text-white/90 tabular-nums">
            {status.pendingCount}
          </dd>
        </div>
        <div class="flex flex-col-reverse">
          <dt class="nk-meta">Devices connected</dt>
          <dd class="text-lg text-white/90 tabular-nums">
            {status.connectedPeers.length}
          </dd>
        </div>
        <div class="flex flex-col-reverse">
          <dt class="nk-meta">Last sync</dt>
          <dd
            class="text-[0.9rem] leading-[1.75rem] text-white/90"
            title={status.lastSyncedAt
              ? formatDateTime(status.lastSyncedAt, { year: "always" })
              : undefined}
          >
            {lastSynced}
          </dd>
        </div>
      </dl>
    </div>

    {#if status.conflictCount > 0}
      <a
        href={CONFLICTS_ROUTE}
        onpointerenter={() => noteDeviceFocus("conflict")}
        onpointerleave={() => noteDeviceFocus(null)}
        onfocus={() => noteDeviceFocus("conflict")}
        onblur={() => noteDeviceFocus(null)}
        class="-mx-3 flex min-h-12 items-center justify-between gap-3 rounded-(--nk-radius-inner) px-3 py-3 text-[0.9rem] text-white/90 transition-colors hover:bg-white/5 focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-(--nk-cyan)"
        data-testid="sync-conflicts-link"
      >
        <span>{conflictLabel}</span>
        <span class="text-(--nk-cyan)" aria-hidden="true">Review</span>
      </a>
    {/if}

    <p
      class="flex items-start gap-2 py-3 text-[0.8125rem] leading-snug text-white/60"
    >
      <Icon icon={lock} class="mt-0.5 size-3.5 text-white/50" />
      <span>{PROTECTED_SPACES_NOTE}</span>
    </p>

    <SyncRelayField />
  </div>
</Group>
