<script lang="ts">
  import { onMount } from "svelte";
  import { syncStore } from "$runes";
  import { noteDeviceFocus } from "$lib/components/Places/fx/signals.svelte";
  import { Icon } from "$components";
  import Btn from "$lib/components/Places/ui/Btn.svelte";
  import Group from "$lib/components/Places/ui/Group.svelte";
  import AddDevice from "./AddDevice.svelte";
  import type { DeviceIdentity } from "$commands";
  import { desktop, deviceUnknown, laptop, phone } from "$lib/assets/icons";
  import {
    currentDeviceFirst,
    describeDeviceConnection,
    deviceConnection,
    deviceKind,
    devicePlatformLabel,
    formatRelativeTime,
    type DeviceKind,
  } from "$lib/sync/view";

  const DEVICE_ICONS: Record<DeviceKind, string> = {
    laptop,
    phone,
    desktop,
    unknown: deviceUnknown,
  };

  const RELATIVE_TIME_REFRESH_MS = 30_000;

  interface Props {
    identity: DeviceIdentity | null;
  }

  let { identity }: Props = $props();

  let now = $state(Date.now());
  let confirming = $state<number | null>(null);

  const connections = $derived(syncStore.status.peerConnections);
  const others = $derived(syncStore.devices.filter(d => !d.isCurrent));
  const ordered = $derived(currentDeviceFirst(syncStore.devices));
  const inviter = $derived(syncStore.invitingDevice);

  onMount(() => {
    const timer = setInterval(() => {
      now = Date.now();
    }, RELATIVE_TIME_REFRESH_MS);
    return () => clearInterval(timer);
  });

  async function confirmRemove(deviceIndex: number) {
    confirming = null;
    await syncStore.remove(deviceIndex);
  }
</script>

<div data-testid="sync-devices">
  <Group
    title="Trusted devices"
    note={syncStore.relayUrl === ""
      ? "Devices in your account. On one network they find each other at once."
      : "Devices in your account. On one network they find each other at once, and after that also through your relay."}
  >
    {#each ordered as device (device.deviceIndex)}
      {@const connection = deviceConnection(device, connections)}
      <div
        class="flex items-center justify-between gap-3 py-3"
        role="group"
        onpointerenter={() =>
          noteDeviceFocus(
            device.isCurrent ? null : `device-${device.deviceIndex}`,
          )}
        onpointerleave={() => noteDeviceFocus(null)}
        onfocusin={() =>
          noteDeviceFocus(
            device.isCurrent ? null : `device-${device.deviceIndex}`,
          )}
        onfocusout={() => noteDeviceFocus(null)}
      >
        <div class="flex min-w-0 items-center gap-3">
          <div
            class="flex size-10 shrink-0 items-center justify-center rounded-(--nk-radius-inner) bg-white/5 text-(--nk-cyan-soft)"
            data-testid="sync-device-icon"
            data-device-kind={deviceKind(device.devicePlatform)}
            aria-hidden="true"
          >
            <Icon
              icon={DEVICE_ICONS[deviceKind(device.devicePlatform)]}
              class="size-5"
            />
          </div>
          <div class="min-w-0">
            <div class="flex flex-wrap items-center gap-2">
              <span class="truncate text-[0.9rem] font-medium text-white/90">
                {device.deviceName}
              </span>
              {#if device.isCurrent}
                <span class="nk-chip">This device</span>
              {/if}
            </div>
            <div
              class="nk-meta mt-0.5 flex items-center gap-1.5"
              data-testid="sync-device-status"
              data-connection={connection.kind === "connected"
                ? (connection.path ?? "pending")
                : connection.kind}
            >
              {#if connection.kind === "connected"}
                <span
                  class="size-1.5 shrink-0 rounded-full bg-green-400"
                  aria-hidden="true"
                ></span>
              {/if}
              <span>
                {devicePlatformLabel(device.devicePlatform)}
                {#if !device.isCurrent}
                  · {describeDeviceConnection(
                    connection,
                    device.lastSeenAt,
                    now,
                  )}
                {/if}
              </span>
            </div>
          </div>
        </div>
        {#if !device.isCurrent}
          {#if confirming === device.deviceIndex}
            <div
              class="flex shrink-0 items-center gap-1"
              role="group"
              aria-label={`Remove ${device.deviceName}?`}
            >
              <Btn
                kind="danger"
                onclick={() => confirmRemove(device.deviceIndex)}
              >
                Remove
              </Btn>
              <Btn onclick={() => (confirming = null)}>Keep</Btn>
            </div>
          {:else}
            <Btn
              kind="danger"
              onclick={() => (confirming = device.deviceIndex)}
              aria-label={`Remove ${device.deviceName}`}
            >
              Remove
            </Btn>
          {/if}
        {/if}
      </div>
    {/each}

    {#if inviter}
      <div
        class="flex min-w-0 items-center gap-3 py-3"
        data-testid="sync-inviting-device"
      >
        <div
          class="flex size-10 shrink-0 items-center justify-center rounded-(--nk-radius-inner) bg-white/5 text-(--nk-cyan-soft)"
          aria-hidden="true"
        >
          <Icon
            icon={DEVICE_ICONS[deviceKind(inviter.devicePlatform)]}
            class="size-5"
          />
        </div>
        <div class="min-w-0">
          <span class="block truncate text-[0.9rem] font-medium text-white/90">
            {inviter.deviceName}
          </span>
          <span class="nk-meta mt-0.5 block">
            {devicePlatformLabel(inviter.devicePlatform)} · Not connected yet
          </span>
        </div>
      </div>
    {/if}

    {#if confirming !== null}
      <p class="nk-meta py-3" role="note">
        It stops syncing with this device until you allow it again. It keeps
        your recovery phrase, so it isn't locked out.
      </p>
    {/if}

    {#if !inviter && others.length === 0}
      <p class="nk-body py-3">
        No other device yet. Add one with a code from this device.
      </p>
    {/if}

    <AddDevice />

    {#if syncStore.removedDevices.length > 0}
      <div class="py-3">
        <h3 class="nk-label mb-1 font-sans font-normal">Removed devices</h3>
        <ul class="divide-y divide-white/6">
          {#each syncStore.removedDevices as removed (removed.devicePubHex)}
            <li class="flex items-center justify-between gap-3 py-2.5">
              <div class="min-w-0">
                <p class="truncate text-[0.9rem] text-white/80">
                  {removed.deviceName}
                </p>
                <p class="nk-meta">
                  Removed {formatRelativeTime(removed.removedAt, now)}
                </p>
              </div>
              <Btn
                onclick={() => syncStore.allow(removed.devicePubHex)}
                aria-label={`Allow ${removed.deviceName} again`}
              >
                Allow again
              </Btn>
            </li>
          {/each}
        </ul>
      </div>
    {/if}

    {#if identity}
      <div class="py-3">
        <p class="nk-meta">Account fingerprint</p>
        <p class="mt-1 font-mono text-[0.75rem] text-white/60">
          {identity.masterPubHex.slice(0, 16)}...
        </p>
      </div>
    {/if}
  </Group>
</div>
