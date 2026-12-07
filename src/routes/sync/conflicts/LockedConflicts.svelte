<script lang="ts">
  import { Icon } from "$components";
  import { lock } from "$icons";
  import { lockedCountLabel } from "$lib/sync/conflictView";
  import type { UnlockState } from "$runes";

  interface Props {
    spaceId: string;
    label: string;
    count: number;
    unlock: UnlockState | undefined;
    onunlock: (password: string) => Promise<boolean>;
  }

  let { spaceId, label, count, unlock, onunlock }: Props = $props();

  let password = $state("");

  const headingId = $derived(`locked-${spaceId}-heading`);
  const fieldId = $derived(`locked-${spaceId}-password`);
  const helpId = $derived(`locked-${spaceId}-help`);
  const errorId = $derived(`locked-${spaceId}-error`);
  const busy = $derived(unlock?.busy ?? false);
  const error = $derived(unlock?.error ?? null);

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (!password.trim() || busy) return;
    const opened = await onunlock(password);
    if (opened) password = "";
  }
</script>

<section
  aria-labelledby={headingId}
  class="rounded-2xl border border-white/5 bg-(--nk-surface) p-4 sm:p-6"
  data-testid="locked-conflicts"
>
  <div class="flex items-start gap-3">
    <span
      class="flex size-9 shrink-0 items-center justify-center rounded-full border border-white/10 bg-white/4 text-white/70"
    >
      <Icon icon={lock} class="size-4" />
    </span>
    <div class="min-w-0">
      <h2
        id={headingId}
        tabindex="-1"
        class="nk-title scroll-mt-12 text-xl outline-none focus-visible:outline-2 focus-visible:outline-offset-4 focus-visible:outline-(--nk-cyan)"
      >
        {label}
      </h2>
      <p class="mt-1 text-sm text-white/62">{lockedCountLabel(count)}</p>
    </div>
  </div>

  <form class="mt-5 space-y-3" onsubmit={submit}>
    <div>
      <label for={fieldId} class="block text-sm text-white/70">
        Password for this protected space
      </label>
      <input
        id={fieldId}
        type="password"
        autocomplete="off"
        bind:value={password}
        disabled={busy}
        aria-describedby={error ? `${helpId} ${errorId}` : helpId}
        aria-invalid={error ? "true" : undefined}
        class="mt-1 min-h-11 w-full rounded-lg border border-white/10 bg-black/20 px-3 py-2 text-sm text-white outline-none placeholder:text-white/50 focus:border-(--nk-cyan) aria-invalid:border-red-400/60"
      />
      <p id={helpId} class="mt-1 text-xs text-white/50">
        Nothing from this space is shown until you unlock it. The password is
        only checked on this device.
      </p>
    </div>
    {#if error}
      <p
        id={errorId}
        class="rounded-lg border border-red-500/20 bg-red-500/5 p-3 text-sm text-red-300"
        role="alert"
      >
        {error}
      </p>
    {/if}
    <button
      type="submit"
      disabled={busy || !password.trim()}
      class="min-h-11 rounded-lg bg-(--nk-cyan) px-5 py-2 text-sm font-medium text-zinc-950 transition-colors hover:bg-(--nk-cyan-soft) focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-(--nk-cyan) disabled:cursor-not-allowed disabled:opacity-50"
    >
      {busy ? "Unlocking…" : "Unlock to review"}
    </button>
  </form>
</section>
