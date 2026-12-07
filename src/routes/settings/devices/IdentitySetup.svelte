<script lang="ts">
  import { hostname } from "@tauri-apps/plugin-os";
  import {
    generateSeedPhrase,
    getDeviceInfo,
    initializeDevice,
    type DeviceIdentity,
    type SyncSecretsStatus,
  } from "$commands";
  import { syncStore, notice } from "$runes";
  import { errorDetails } from "$lib/utils";
  import Btn from "$lib/components/Places/ui/Btn.svelte";
  import Field from "$lib/components/Places/ui/Field.svelte";
  import Group from "$lib/components/Places/ui/Group.svelte";
  import Panel from "$lib/components/Places/ui/Panel.svelte";
  import SeedPhraseInput from "./SeedPhraseInput.svelte";
  import SyncKeyringNotice from "./SyncKeyringNotice.svelte";

  interface Props {
    secretsStatus: SyncSecretsStatus;
    oncreated: (identity: DeviceIdentity | null) => void | Promise<void>;
  }

  let { secretsStatus, oncreated }: Props = $props();

  let seedPhrase = $state("");
  let setupMode: "idle" | "generate" | "restore" = $state("idle");
  let deviceNameInput = $state("");
  let seedPhraseInput = $state("");
  let confirmed = $state(false);
  let isSettingUp = $state(false);

  async function handleGenerateIdentity() {
    setupMode = "generate";
    try {
      seedPhrase = await generateSeedPhrase();
      const name = await hostname();
      deviceNameInput = name || "My Device";
    } catch (e) {
      notice.error("Couldn't create a recovery phrase", errorDetails(e));
      setupMode = "idle";
    }
  }

  async function handleRestoreIdentity() {
    setupMode = "restore";
    try {
      const name = await hostname();
      deviceNameInput = name || "My Device";
    } catch {
      deviceNameInput = "My Device";
    }
  }

  async function handleConfirmSetup() {
    isSettingUp = true;
    const phrase = setupMode === "generate" ? seedPhrase : seedPhraseInput;
    try {
      await initializeDevice(phrase, deviceNameInput);
      const identity = await getDeviceInfo();
      await syncStore.refresh();
      seedPhrase = "";
      seedPhraseInput = "";
      setupMode = "idle";
      confirmed = false;
      await oncreated(identity);
      notice.silent("Device identity created");
    } catch (e) {
      notice.error("Couldn't finish setup", errorDetails(e));
    } finally {
      isSettingUp = false;
    }
  }
</script>

<Group
  title="Sync"
  note="Start sync on this device, or join your other devices with your recovery phrase."
>
  {#if secretsStatus === "store_unavailable"}
    <div class="py-3"><SyncKeyringNotice /></div>
  {:else if setupMode === "idle"}
    <div class="flex flex-col gap-2 py-3">
      <Btn kind="primary" onclick={handleGenerateIdentity}>
        Create a new identity
      </Btn>
      <Btn onclick={handleRestoreIdentity}>Restore with recovery phrase</Btn>
    </div>
  {:else if setupMode === "generate"}
    <div class="space-y-4 py-3">
      <div>
        <p class="text-[0.9rem] font-medium text-white/90">
          Your recovery phrase
        </p>
        <p class="nk-body mt-1 mb-3">
          Write these 24 words down. They're the only way to link a new device
          or recover your identity.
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
          I've written down my recovery phrase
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
          {isSettingUp ? "Setting up…" : "Create identity"}
        </Btn>
      </div>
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
          {isSettingUp ? "Restoring…" : "Restore identity"}
        </Btn>
      </div>
    </div>
  {/if}
</Group>
