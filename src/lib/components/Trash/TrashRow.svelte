<script lang="ts">
  import { Icon } from "$components";
  import Btn from "$lib/components/Places/ui/Btn.svelte";
  import { PROTECTED_MEDIA_ATTRIBUTE } from "$lib/utils/protectedMedia";
  import { trashCopy } from "$lib/trash/copy";
  import { trashTypeIcon } from "$lib/trash/typeIcon";

  const LIFE_DAYS = 30;
  const SOON_DAYS = 7;
  const MIN_LIFE = 0.03;

  interface Props {
    id: string;
    title: string;
    type: string;
    typeLabel: string;
    daysLeft: number;
    daysLeftLabel: string;
    thumbnail: string | null;
    sealed?: boolean;
    confirming: boolean;
    busy: boolean;
    onRestore: () => void;
    onAskDelete: () => void;
    onCancelDelete: () => void;
    onConfirmDelete: () => void;
    onHover?: (id: string | null) => void;
  }

  let {
    id,
    title,
    type,
    typeLabel,
    daysLeft,
    daysLeftLabel,
    thumbnail,
    sealed = false,
    confirming,
    busy,
    onRestore,
    onAskDelete,
    onCancelDelete,
    onConfirmDelete,
    onHover,
  }: Props = $props();

  let cancelButton = $state<HTMLButtonElement>();

  $effect(() => {
    if (confirming) cancelButton?.focus();
  });
</script>

<li
  class="py-2.5"
  data-testid="trash-row"
  data-memory-id={id}
  onpointerenter={() => onHover?.(id)}
  onpointerleave={() => onHover?.(null)}
  onfocusin={() => onHover?.(id)}
  onfocusout={() => onHover?.(null)}
>
  <div class="flex items-center gap-3">
    {#if thumbnail}
      <img
        src={thumbnail}
        alt=""
        class="size-11 shrink-0 rounded-(--nk-radius-inner) object-cover"
        {...sealed ? { [PROTECTED_MEDIA_ATTRIBUTE]: "" } : {}}
      />
    {:else}
      <span
        class="grid size-11 shrink-0 place-items-center rounded-(--nk-radius-inner) bg-white/6 text-white/50"
      >
        <Icon icon={trashTypeIcon(type)} class="size-5" />
      </span>
    {/if}
    <span class="min-w-0 flex-1">
      <span class="block truncate font-serif text-[0.98rem] text-white/90">
        {title}
      </span>
      <span class="nk-meta block">{typeLabel} · {daysLeftLabel}</span>
      <span
        class="mt-1.5 block h-0.5 overflow-hidden rounded-[1px] bg-white/8"
        aria-hidden="true"
        data-soon={daysLeft < SOON_DAYS}
      >
        <i
          class={[
            "block h-full origin-left transition-transform duration-300 motion-reduce:transition-none",
            daysLeft < SOON_DAYS ? "bg-(--nk-amber)" : "bg-(--nk-cyan)/70",
          ]}
          style:transform="scaleX({Math.max(MIN_LIFE, daysLeft / LIFE_DAYS)})"
        ></i>
      </span>
    </span>
  </div>

  {#if confirming}
    <div
      class="mt-2 rounded-(--nk-radius-inner) bg-white/5 px-3 py-2.5"
      role="alertdialog"
      aria-label={trashCopy.confirm.deleteQuestion(1)}
    >
      <p class="text-[0.875rem] text-white/90">
        {trashCopy.confirm.deleteQuestion(1)}
      </p>
      <p class="nk-meta">{trashCopy.confirm.deleteLine}</p>
      <div class="mt-1.5 flex gap-1">
        <button
          type="button"
          bind:this={cancelButton}
          onclick={onCancelDelete}
          disabled={busy}
          class="inline-flex min-h-11 cursor-pointer items-center rounded-(--nk-radius-inner) border border-white/14 px-4 text-[0.8125rem] font-medium text-white/85 transition-colors hover:border-white/30 hover:text-white focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-(--nk-cyan) disabled:opacity-50 pointer-coarse:min-h-11"
        >
          {trashCopy.confirm.cancel}
        </button>
        <Btn kind="danger" disabled={busy} onclick={onConfirmDelete}>
          {busy
            ? trashCopy.confirm.deleteBusy
            : trashCopy.confirm.deleteConfirm}
        </Btn>
      </div>
    </div>
  {:else}
    <div class="mt-1 flex justify-end gap-1">
      <Btn kind="quiet" onclick={onRestore}>{trashCopy.page.restore}</Btn>
      <Btn kind="danger" onclick={onAskDelete}>{trashCopy.page.deleteNow}</Btn>
    </div>
  {/if}
</li>
