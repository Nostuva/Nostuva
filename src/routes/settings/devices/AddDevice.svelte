<script lang="ts">
  import { onDestroy } from "svelte";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import {
    NEEDS_PHRASE,
    answerPairingRequest,
    cancelPairingInvite,
    copySensitive,
    createPairingInvite,
    unlockAccountKey,
    type PairingFinished,
    type PairingInvite,
    type PairingRequest,
  } from "$commands";
  import { notice } from "$runes";
  import { errorDetails } from "$lib/utils";
  import { devicePlatformLabel } from "$lib/sync/view";
  import Btn from "$lib/components/Places/ui/Btn.svelte";
  import Notice from "$lib/components/Places/ui/Notice.svelte";
  import Panel from "$lib/components/Places/ui/Panel.svelte";
  import SeedPhraseInput from "./SeedPhraseInput.svelte";

  type Step =
    | { kind: "closed" }
    | { kind: "opening" }
    | { kind: "phrase"; error: string | null }
    | { kind: "showing"; invite: PairingInvite }
    | { kind: "asking"; request: PairingRequest }
    | { kind: "waiting"; deviceName: string }
    | { kind: "done"; result: PairingFinished };

  let step = $state<Step>({ kind: "closed" });
  let phrase = $state("");
  let now = $state(Date.now());
  let ticker: ReturnType<typeof setInterval> | undefined;
  let unlisten: UnlistenFn[] = [];

  const secondsLeft = $derived(
    step.kind === "showing"
      ? Math.max(0, Math.ceil((step.invite.expiresAt - now) / 1000))
      : 0,
  );

  onDestroy(() => {
    stopListening();
    if (step.kind === "showing" || step.kind === "asking") {
      void cancelPairingInvite();
    }
  });

  function stopListening() {
    clearInterval(ticker);
    unlisten.forEach(stop => stop());
    unlisten = [];
  }

  async function open() {
    step = { kind: "opening" };
    try {
      const invite = await createPairingInvite();
      await startListening();
      step = { kind: "showing", invite };
    } catch (e) {
      const detail = errorDetails(e);
      if (detail === NEEDS_PHRASE) {
        step = { kind: "phrase", error: null };
        return;
      }
      step = { kind: "closed" };
      notice.error("Couldn't show a code", detail);
    }
  }

  async function startListening() {
    stopListening();
    now = Date.now();
    ticker = setInterval(() => (now = Date.now()), 1000);
    unlisten = await Promise.all([
      listen<PairingRequest>("pairing:request", event => {
        step = { kind: "asking", request: event.payload };
      }),
      listen<PairingFinished>("pairing:finished", event => {
        stopListening();
        step = { kind: "done", result: event.payload };
      }),
    ]);
  }

  async function unlock() {
    try {
      await unlockAccountKey(phrase);
      phrase = "";
      await open();
    } catch (e) {
      step = { kind: "phrase", error: errorDetails(e) };
    }
  }

  async function answer(approve: boolean) {
    if (step.kind !== "asking") return;
    const deviceName = step.request.deviceName;
    step = { kind: "waiting", deviceName };
    try {
      await answerPairingRequest(approve);
    } catch (e) {
      notice.error("Couldn't answer", errorDetails(e));
    }
  }

  async function close() {
    const wasOpen = step.kind === "showing" || step.kind === "asking";
    stopListening();
    step = { kind: "closed" };
    phrase = "";
    if (wasOpen) await cancelPairingInvite().catch(() => {});
  }

  async function copyCode(code: string) {
    try {
      await copySensitive(code);
      notice.silent("Code copied", "It's cleared from the clipboard in 60 s.");
    } catch (e) {
      notice.error("Couldn't copy the code", errorDetails(e));
    }
  }
</script>

{#if step.kind === "closed" || step.kind === "opening"}
  <div class="py-3">
    <Btn
      kind="primary"
      onclick={open}
      disabled={step.kind === "opening"}
      data-testid="add-device"
    >
      {step.kind === "opening" ? "Getting a code…" : "Add a device"}
    </Btn>
  </div>
{:else}
  <div class="py-3" data-testid="add-device-panel" data-step={step.kind}>
    <Panel>
      <div class="space-y-4">
        {#if step.kind === "phrase"}
          <div>
            <p class="text-[0.9rem] font-medium text-white/90">
              Enter your recovery phrase once
            </p>
            <p class="nk-body mt-1">
              This device was set up before devices could be added with a code.
              After this, it keeps what it needs in the system keychain.
            </p>
          </div>
          <SeedPhraseInput
            id="add-device-phrase"
            label="Your recovery phrase"
            bind:value={phrase}
          />
          {#if step.error}
            <Notice tone="error" role="alert">{step.error}</Notice>
          {/if}
          <div class="flex gap-3">
            <Btn kind="quiet" onclick={close}>Cancel</Btn>
            <Btn kind="primary" onclick={unlock} disabled={!phrase.trim()}>
              Continue
            </Btn>
          </div>
        {:else if step.kind === "showing"}
          <div>
            <p class="text-[0.9rem] font-medium text-white/90">
              Scan this code on your new device
            </p>
            <p class="nk-body mt-1">
              In Nostuva on the new device, open Settings → Devices and choose
              Join with a code. On a computer, paste the code instead.
            </p>
          </div>
          <div class="flex flex-col gap-4 sm:flex-row sm:items-start">
            <div
              class="size-48 shrink-0 overflow-hidden rounded-(--nk-radius-inner) bg-white p-2 [&>svg]:size-full"
              role="img"
              aria-label="Pairing QR code"
              data-testid="pairing-qr"
            >
              <!-- eslint-disable-next-line svelte/no-at-html-tags -- SVG made by Rust from our own code -->
              {@html step.invite.qrSvg}
            </div>
            <div class="min-w-0 flex-1 space-y-3">
              <p
                class="font-mono text-[0.75rem] break-all text-white/60 select-all"
                data-testid="pairing-code"
              >
                {step.invite.code}
              </p>
              <Btn
                onclick={() =>
                  step.kind === "showing" && copyCode(step.invite.code)}
              >
                Copy code
              </Btn>
              <p class="nk-meta tabular-nums" role="timer">
                {#if secondsLeft > 0}
                  Works once, for {Math.floor(secondsLeft / 60)}:{String(
                    secondsLeft % 60,
                  ).padStart(2, "0")}
                {:else}
                  This code has expired.
                {/if}
              </p>
            </div>
          </div>
          <div class="flex gap-3">
            <Btn kind="quiet" onclick={close}>Cancel</Btn>
            {#if secondsLeft === 0}
              <Btn onclick={open}>Show a new code</Btn>
            {/if}
          </div>
        {:else if step.kind === "asking"}
          <p class="text-[0.9rem] font-medium text-white/90" role="alert">
            Add {step.request.deviceName}? Check that it shows
            <span class="font-mono tabular-nums" data-testid="pairing-check"
              >{step.request.check}</span
            >.
          </p>
          <p class="nk-body">
            {devicePlatformLabel(step.request.platform)} · It gets your whole library
            and syncs with your devices from now on. If it shows other digits or none,
            don't add it: someone else used the code.
          </p>
          <div class="flex gap-3">
            <Btn kind="quiet" onclick={() => answer(false)}>Don't add</Btn>
            <Btn kind="primary" onclick={() => answer(true)}>Add</Btn>
          </div>
        {:else if step.kind === "waiting"}
          <p class="text-[0.9rem] font-medium text-white/90" role="status">
            Adding {step.deviceName}…
          </p>
        {:else if step.kind === "done"}
          <p class="text-[0.9rem] font-medium text-white/90" role="status">
            {step.result.added
              ? `${step.result.deviceName} added`
              : `${step.result.deviceName} wasn't added`}
          </p>
          {#if step.result.added}
            <p class="nk-body">
              It starts syncing as soon as both devices are open.
            </p>
          {/if}
          <div class="flex gap-3">
            <Btn onclick={close}>Done</Btn>
          </div>
        {/if}
      </div>
    </Panel>
  </div>
{/if}
