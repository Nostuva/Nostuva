<script lang="ts">
  import { onDestroy, type Snippet } from "svelte";
  import SavedMark from "$lib/settings/SavedMark.svelte";
  import type { RowIds } from "./rowIds";

  interface Props {
    id: string;
    title: string;
    note?: string;
    saved?: string;
    stack?: boolean;
    unavailable?: boolean;
    onpreview?: (on: boolean) => void;
    control?: Snippet<[RowIds]>;
    children?: Snippet;
  }

  let {
    id,
    title,
    note,
    saved,
    stack = false,
    unavailable = false,
    onpreview,
    control,
    children,
  }: Props = $props();

  let hovered = false;
  let focused = false;

  onDestroy(() => preview(false, false));

  function preview(hover: boolean | null, focus: boolean | null) {
    const was = hovered || focused;
    hovered = hover ?? hovered;
    focused = focus ?? focused;
    if (was !== (hovered || focused)) onpreview?.(hovered || focused);
  }

  const ids = $derived<RowIds>({
    labelledby: `${id}-label`,
    describedby: note ? `${id}-help` : undefined,
  });
</script>

<div
  {id}
  role="group"
  aria-labelledby={ids.labelledby}
  aria-disabled={unavailable || undefined}
  aria-describedby={unavailable ? ids.describedby : undefined}
  class="place-row -mx-3 scroll-mt-24 rounded-(--nk-radius-inner) px-3 py-3"
  onpointerenter={onpreview && (() => preview(true, null))}
  onpointerleave={onpreview && (() => preview(false, null))}
  onfocusin={onpreview && (() => preview(null, true))}
  onfocusout={onpreview &&
    (event =>
      preview(
        null,
        event.currentTarget.contains(event.relatedTarget as Node | null),
      ))}
>
  <div class="flex items-start justify-between gap-4">
    <div class="min-w-0 flex-1">
      <div class="flex min-h-6 items-center gap-2">
        <p
          id={ids.labelledby}
          class={[
            "text-[0.9rem] leading-snug font-medium",
            unavailable ? "text-white/60" : "text-white/90",
          ]}
        >
          {title}
        </p>
        {#if saved}<SavedMark id={saved} />{/if}
      </div>
      {#if note}<p id={ids.describedby} class="nk-body mt-0.5">{note}</p>{/if}
    </div>
    {#if control && !stack}
      <div class="shrink-0 pt-0.5">{@render control(ids)}</div>
    {/if}
  </div>
  {#if control && stack}
    <div class="mt-2.5">{@render control(ids)}</div>
  {/if}
  {#if children}
    <div class="mt-3">{@render children()}</div>
  {/if}
</div>
