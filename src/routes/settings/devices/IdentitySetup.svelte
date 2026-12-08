<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { hostname, type as osType } from "@tauri-apps/plugin-os";
  import {
    copySensitive,
    forgetUnpairedIdentity,
    generateSeedPhrase,
    getDeviceInfo,
    initializeDevice,
    finishPhraseJoin,
    joinWithPairingCode,
    type DeviceIdentity,
    type SyncSecretsStatus,
  } from "$commands";
  import { syncStore, notice } from "$runes";
  import { errorDetails } from "$lib/utils";
  import { joinSearch, JOIN_SEARCH_MS } from "$lib/sync/view";
  import { cancelScan, scanQrCode } from "$lib/sync/scanCode";
  import Btn from "$lib/components/Places/ui/Btn.svelte";
  import Field from "$lib/components/Places/ui/Field.svelte";
  import Group from "$lib/components/Places/ui/Group.svelte";
  import Panel from "$lib/components/Places/ui/Panel.svelte";
  import SeedPhraseInput from "./SeedPhraseInput.svelte";
  import SyncKeyringNotice from "./SyncKeyringNotice.svelte";

  interface Props {
    secretsStatus: SyncSecretsStatus;
    oncreated: (identity: DeviceIdentity | null) => void | Promise<void>;
    /** A phrase join left before it found a device: look again. */
    resumeJoin?: DeviceIdentity | null;
  }

  let { secretsStatus, oncreated, resumeJoin = null }: Props = $props();

  let seedPhrase = $state("");
  let setupMode = $state<
    "idle" | "generate" | "restore" | "looking" | "join" | "joining"
  >("idle");
  let pairingCode = $state("");
  let check = $state<string | null>(null);
  let scanning = $state(false);
  const canScan = ["android", "ios"].includes(osType());
  let deviceNameInput = $state("");
  let seedPhraseInput = $state("");
  let confirmed = $state(false);
  let isSettingUp = $state(false);
  let joined = $state<DeviceIdentity | null>(null);
  let searchStartedAt = $state(0);
  let now = $state(Date.now());
  let ticker: ReturnType<typeof setInterval> | undefined;

  const search = $derived(
    setupMode === "looking"
      ? joinSearch(syncStore.status, searchStartedAt, now)
      : null,
  );

  $effect(() => {
    if (search === "found" && joined) void finish(joined);
  });

  onDestroy(() => clearInterval(ticker));

  onMount(() => {
    if (!resumeJoin) return;
    joined = resumeJoin;
    setupMode = "looking";
    startLooking();
  });

  function startLooking() {
    searchStartedAt = Date.now();
    now = searchStartedAt;
    clearInterval(ticker);
    ticker = setInterval(() => {
      now = Date.now();
      if (now - searchStartedAt > JOIN_SEARCH_MS) clearInterval(ticker);
    }, 1000);
  }

  async function finish(identity: DeviceIdentity | null) {
    clearInterval(ticker);
    if (joined) {
      await finishPhraseJoin().catch(error =>
        notice.error("Couldn't finish joining", errorDetails(error)),
      );
    }
    seedPhrase = "";
    seedPhraseInput = "";
    setupMode = "idle";
    confirmed = false;
    joined = null;
    await oncreated(identity);
  }

  async function tryAnotherPhrase() {
    clearInterval(ticker);
    try {
      await forgetUnpairedIdentity();
      joined = null;
      setupMode = "restore";
      await syncStore.refresh();
    } catch (e) {
      notice.error("Couldn't go back", errorDetails(e));
    }
  }

  async function handleGenerateIdentity() {
    setupMode = "generate";
    try {
      seedPhrase = await generateSeedPhrase();
      await suggestDeviceName();
    } catch (e) {
      notice.error("Couldn't create a recovery phrase", errorDetails(e));
      setupMode = "idle";
    }
  }

  const FALLBACK_NAMES: Record<string, string> = {
    android: "Android phone",
    ios: "iPhone",
  };

  async function suggestDeviceName() {
    const fallback = FALLBACK_NAMES[osType()] ?? "My Device";
    const name = await hostname().catch(() => null);
    deviceNameInput = name && name !== "localhost" ? name : fallback;
  }

  async function handleRestoreIdentity() {
    setupMode = "restore";
    await suggestDeviceName();
  }

  async function handleJoin() {
    setupMode = "join";
    pairingCode = "";
    await suggestDeviceName();
  }

  async function scanCode() {
    scanning = true;
    const scanned = await scanQrCode();
    scanning = false;
    if (scanned === null) return;
    pairingCode = scanned;
    await joinWithCode();
  }

  async function joinWithCode() {
    setupMode = "joining";
    const stopChecking = await listen<{ check: string }>(
      "pairing:check",
      event => (check = event.payload.check),
    );
    try {
      const identity = await joinWithPairingCode(
        pairingCode.trim(),
        deviceNameInput,
      );
      pairingCode = "";
      await syncStore.refresh();
      await finish(identity);
      notice.silent("This device joined your account");
    } catch (e) {
      setupMode = "join";
      notice.error("Couldn't join", errorDetails(e));
    } finally {
      stopChecking();
      check = null;
    }
  }

  async function copyPhrase() {
    try {
      await copySensitive(seedPhrase);
      notice.silent(
        "Phrase copied",
        "It's cleared from the clipboard in 60 s.",
      );
    } catch (e) {
      notice.error("Couldn't copy the phrase", errorDetails(e));
    }
  }

  async function handleConfirmSetup() {
    isSettingUp = true;
    const phrase = setupMode === "generate" ? seedPhrase : seedPhraseInput;
    try {
      await initializeDevice(phrase, deviceNameInput, setupMode === "restore");
      const identity = await getDeviceInfo();
      await syncStore.refresh();
      if (setupMode === "restore") {
        joined = identity;
        setupMode = "looking";
        startLooking();
        await syncStore.start();
        return;
      }
      await finish(identity);
      notice.silent("Account created");
    } catch (e) {
      notice.error("Couldn't finish setup", errorDetails(e));
    } finally {
      isSettingUp = false;
    }
  }
</script>

<Group
  title="Sync"
  note="Start sync on this device, or join your other devices with a code from one of them."
>
  {#if secretsStatus === "store_unavailable"}
    <div class="py-3"><SyncKeyringNotice /></div>
  {:else if setupMode === "idle"}
    <div class="flex flex-col gap-2 py-3">
      <Btn kind="primary" onclick={handleJoin}>Join with a code</Btn>
      <Btn onclick={handleGenerateIdentity}>Create a new account</Btn>
      <Btn kind="quiet" onclick={handleRestoreIdentity}>
        Restore with recovery phrase
      </Btn>
    </div>
  {:else if setupMode === "generate"}
    <div class="space-y-4 py-3">
      <div>
        <p class="text-[0.9rem] font-medium text-white/90">
          Your recovery phrase
        </p>
        <p class="nk-body mt-1 mb-3">
          Write these 24 words down or keep them in a password manager. You see
          them only now. They recover your account if you lose every device.
        </p>
        <Panel>
          <ol class="grid grid-cols-3 gap-x-3 gap-y-2 sm:grid-cols-4">
            {#each seedPhrase.split(" ") as word, i (i)}
              <li class="flex items-baseline gap-1.5">
                <span class="nk-meta tabular-nums">{i + 1}.</span>
                <span class="text-[0.875rem] text-white/90">{word}</span>
              </li>
            {/each}
          </ol>
        </Panel>
        <Btn class="mt-3" onclick={copyPhrase}>Copy phrase</Btn>
      </div>
      <div>
        <label for="device-name" class="nk-body mb-2 block">Device name</label>
        <Field
          id="device-name"
          type="text"
          label="Device name"
          bind:value={deviceNameInput}
          placeholder="e.g. MacBook Pro"
        />
      </div>
      <label class="flex min-h-11 items-start gap-3">
        <input
          type="checkbox"
          bind:checked={confirmed}
          class="mt-0.5 size-4 rounded border-white/20 accent-(--nk-cyan)"
        />
        <span class="text-[0.875rem] text-white/80">
          I've saved my recovery phrase
        </span>
      </label>
      <div class="flex gap-3">
        <Btn
          kind="quiet"
          onclick={() => {
            setupMode = "idle";
            seedPhrase = "";
            confirmed = false;
          }}
        >
          Cancel
        </Btn>
        <Btn
          kind="primary"
          onclick={handleConfirmSetup}
          disabled={!confirmed || isSettingUp || !deviceNameInput.trim()}
        >
          {isSettingUp ? "Setting up…" : "Create account"}
        </Btn>
      </div>
    </div>
  {:else if setupMode === "join" || setupMode === "joining"}
    <div class="space-y-4 py-3" data-testid="join-with-code">
      {#if setupMode === "joining"}
        <p class="text-[0.9rem] font-medium text-white/90" role="status">
          Waiting for your other device…
        </p>
        {#if check}
          <p class="nk-body">
            Check that your other device shows
            <span
              class="font-mono text-white/90 tabular-nums"
              data-testid="pairing-check">{check}</span
            >, then choose Add there.
          </p>
        {:else}
          <p class="nk-body">Choose Add there to let this device in.</p>
        {/if}
      {:else}
        <p class="nk-body">
          On a device that already syncs, open Settings → Devices and choose Add
          a device. {canScan
            ? "Scan the code it shows, or paste it here."
            : "Copy the code it shows and paste it here."}
        </p>
        {#if canScan}
          <Btn kind="primary" onclick={scanCode} disabled={scanning}>
            Scan QR code
          </Btn>
        {/if}
        <div>
          <label for="pairing-code" class="nk-body mb-2 block">Code</label>
          <Field
            id="pairing-code"
            type="text"
            label="Code"
            bind:value={pairingCode}
            placeholder="nostuva-pair:…"
            mono
            autocomplete="off"
            autocapitalize="off"
            spellcheck={false}
          />
        </div>
        <div>
          <label for="device-name-join" class="nk-body mb-2 block"
            >Device name</label
          >
          <Field
            id="device-name-join"
            type="text"
            label="Device name"
            bind:value={deviceNameInput}
            placeholder="e.g. MacBook Pro"
          />
        </div>
        <div class="flex gap-3">
          <Btn
            kind="quiet"
            onclick={() => {
              setupMode = "idle";
              pairingCode = "";
            }}
          >
            Cancel
          </Btn>
          <Btn
            kind={canScan ? "ghost" : "primary"}
            onclick={joinWithCode}
            disabled={!pairingCode.trim() || !deviceNameInput.trim()}
          >
            Join
          </Btn>
        </div>
      {/if}
    </div>
  {:else if setupMode === "looking"}
    <div class="space-y-4 py-3" data-testid="join-search" data-state={search}>
      {#if search === "not-found"}
        <p class="text-[0.9rem] font-medium text-white/90" role="alert">
          No device with this phrase found
        </p>
        <p class="nk-body">
          A phrase join finds only devices on the same Wi-Fi, with Nostuva open.
          If your devices are on different networks, the phrase may well be
          right: add this device with a code instead. If the phrase has a typo,
          setting up anyway makes a separate account that never syncs with your
          devices.
        </p>
        <div class="flex flex-wrap gap-3">
          <Btn kind="quiet" onclick={tryAnotherPhrase}>Try another phrase</Btn>
          <Btn onclick={startLooking}>Keep looking</Btn>
          <Btn kind="primary" onclick={() => finish(joined)}>Set up anyway</Btn>
        </div>
      {:else}
        <p class="text-[0.9rem] font-medium text-white/90" role="status">
          Looking for your devices…
        </p>
        <p class="nk-body">
          Keep Nostuva open on a device that already syncs, on the same Wi-Fi.
        </p>
      {/if}
    </div>
  {:else if setupMode === "restore"}
    <div class="space-y-4 py-3">
      <SeedPhraseInput
        id="seed-input"
        label="Enter your recovery phrase"
        bind:value={seedPhraseInput}
      />
      <div>
        <label for="device-name-restore" class="nk-body mb-2 block"
          >Device name</label
        >
        <Field
          id="device-name-restore"
          type="text"
          label="Device name"
          bind:value={deviceNameInput}
          placeholder="e.g. MacBook Pro"
        />
      </div>
      <div class="flex gap-3">
        <Btn
          kind="quiet"
          onclick={() => {
            setupMode = "idle";
            seedPhraseInput = "";
          }}
        >
          Cancel
        </Btn>
        <Btn
          kind="primary"
          onclick={handleConfirmSetup}
          disabled={isSettingUp ||
            !seedPhraseInput.trim() ||
            !deviceNameInput.trim()}
        >
          {isSettingUp ? "Restoring…" : "Restore account"}
        </Btn>
      </div>
    </div>
  {/if}
</Group>

{#if scanning}
  <div
    class="nk-scan-overlay fixed inset-x-0 bottom-0 z-50 flex justify-center pb-[max(env(safe-area-inset-bottom),1.5rem)]"
  >
    <Btn kind="primary" onclick={cancelScan}>Cancel</Btn>
  </div>
{/if}
