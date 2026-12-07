<script lang="ts">
  import BottomSheet from "$lib/components/BottomSheet.svelte";
  import { trashCopy } from "$lib/trash/copy";

  let {
    open,
    question,
    line,
    confirmLabel,
    busyLabel,
    onConfirm,
    onClose,
  }: {
    open: boolean;
    question: string;
    line?: string;
    confirmLabel: string;
    busyLabel: string;
    onConfirm: () => Promise<void>;
    onClose: () => void;
  } = $props();

  let busy = $state(false);

  async function confirm() {
    if (busy) return;
    busy = true;
    try {
      await onConfirm();
    } finally {
      busy = false;
      onClose();
    }
  }
</script>

<BottomSheet presentation="sheet" {open} onClose={() => !busy && onClose()}>
  <div class="mx-auto flex max-w-md flex-col gap-1 px-5 pt-2 pb-6">
    <h2 class="font-serif text-lg text-white/90">{question}</h2>
    {#if line}
      <p class="text-sm text-white/50">{line}</p>
    {/if}
    <div class="mt-5 grid grid-cols-2 gap-2">
      <button
        type="button"
        onclick={onClose}
        disabled={busy}
        class="min-h-11 rounded-xl border border-white/10 text-sm text-white/70 transition-colors hover:bg-white/5 disabled:opacity-50"
      >
        {trashCopy.confirm.cancel}
      </button>
      <button
        type="button"
        onclick={confirm}
        disabled={busy}
        class="min-h-11 rounded-xl bg-red-500/15 text-sm font-medium text-red-200 transition-colors hover:bg-red-500/25 disabled:opacity-50"
      >
        {busy ? busyLabel : confirmLabel}
      </button>
    </div>
  </div>
</BottomSheet>
