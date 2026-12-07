<script lang="ts">
  import Btn from "$lib/components/Places/ui/Btn.svelte";
  import { trashCopy } from "$lib/trash/copy";

  let {
    count,
    busy,
    onCancel,
    onConfirm,
  }: {
    count: number;
    busy: boolean;
    onCancel: () => void;
    onConfirm: () => void;
  } = $props();

  function focus(button: HTMLButtonElement) {
    button.focus();
  }
</script>

<div
  class="mb-3 rounded-(--nk-radius-inner) bg-white/5 px-3 py-3"
  role="alertdialog"
  aria-label={trashCopy.confirm.emptyQuestion}
>
  <p class="text-[0.9rem] text-white/90">{trashCopy.confirm.emptyQuestion}</p>
  <p class="nk-body mt-0.5">{trashCopy.confirm.emptyLine(count)}</p>
  <div class="mt-2 flex gap-1">
    <button
      type="button"
      {@attach focus}
      onclick={onCancel}
      disabled={busy}
      class="inline-flex min-h-11 cursor-pointer items-center rounded-(--nk-radius-inner) border border-white/14 px-4 text-[0.8125rem] font-medium text-white/85 transition-colors hover:border-white/30 hover:text-white focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-(--nk-cyan) disabled:opacity-50"
      >{trashCopy.confirm.cancel}</button
    >
    <Btn kind="danger" disabled={busy} onclick={onConfirm}>
      {busy ? trashCopy.confirm.emptyBusy : trashCopy.confirm.emptyConfirm}
    </Btn>
  </div>
</div>
