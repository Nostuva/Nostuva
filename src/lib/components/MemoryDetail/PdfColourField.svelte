<script lang="ts">
  import { tick, untrack } from "svelte";
  import { portal } from "$lib/attachments/portal";
  import { visibleBounds } from "$lib/attachments/keepOnScreen";
  import { fitInto } from "$lib/utils/fitInto";
  import { keyboardInset } from "$lib/runes/keyboardInset.svelte";
  import { useLayer } from "$lib/runes/layers.svelte";
  import ColourSwatch from "./ColourSwatch.svelte";
  import DockColourPanel from "$lib/components/Note/dock/DockColourPanel.svelte";
  let {
    label,
    value,
    swatches,
    clearLabel = null,
    compact = false,
    ring = false,
    onChange,
    onClear,
    onFinish,
    disabled = false,
  }: {
    label: string;
    value: string | null;
    swatches: readonly { id: string; label: string; hex: string }[];
    clearLabel?: string | null;
    compact?: boolean;
    ring?: boolean;
    onChange: (color: string) => void;
    onClear?: () => void;
    onFinish?: () => void;
    disabled?: boolean;
  } = $props();
  let open = $state(false);
  let panel = $state<ReturnType<typeof DockColourPanel>>();
  let before: string | null = null;
  let trigger = $state<HTMLElement>();
  let popup = $state<HTMLDivElement>();
  let left = $state(0);
  let top = $state(0);
  let maxHeight = $state(300);
  let placement = 0;
  const popupId = $props.id();
  function place() {
    if (!trigger || !popup) return;
    const version = ++placement;
    const rect = trigger.getBoundingClientRect();
    const bounds = visibleBounds();
    maxHeight = Math.max(88, bounds.bottom - bounds.top - 16);
    left = rect.left;
    top = rect.bottom + 4;
    void tick().then(() => {
      if (!open || !popup || !trigger || version !== placement) return;
      const shift = fitInto(
        popup.getBoundingClientRect(),
        visibleBounds(),
        trigger.getBoundingClientRect(),
      );
      left += shift.dx;
      top += shift.dy;
      keepFieldVisible();
    });
  }
  function keepFieldVisible() {
    void tick().then(() => {
      const field = document.activeElement;
      if (field instanceof HTMLInputElement && popup?.contains(field))
        field.scrollIntoView({ block: "nearest", inline: "nearest" });
    });
  }
  $effect(() => {
    if (!open) return;
    keyboardInset.height;
    untrack(place);
  });
  function settle() {
    if (!open) return;
    open = false;
    onFinish?.();
  }
  $effect(() => {
    if (disabled) settle();
  });
  $effect(() => () => untrack(settle));
  $effect(() => {
    if (!open) return;
    void tick().then(() => {
      if (open)
        popup
          ?.querySelector<HTMLButtonElement>("button")
          ?.focus({ preventScroll: true });
    });
  });
  function finish() {
    open = false;
    onFinish?.();
    trigger?.focus({ preventScroll: true });
  }
  function cancel() {
    panel?.cancel();
    finish();
  }
  useLayer("menu", () => open, cancel);
  $effect(() => {
    if (!open) return;
    function outside(event: PointerEvent) {
      if (
        !(event.target instanceof Node) ||
        trigger?.parentElement?.contains(event.target) ||
        popup?.contains(event.target)
      )
        return;
      settle();
    }
    document.addEventListener("pointerdown", outside, true);
    window.visualViewport?.addEventListener("resize", place);
    return () => {
      document.removeEventListener("pointerdown", outside, true);
      window.visualViewport?.removeEventListener("resize", place);
    };
  });
  function revert() {
    if (before === null) onClear?.();
    else onChange(before);
  }
  function key(event: KeyboardEvent) {
    if (event.key !== "Escape" || !open) return;
    event.preventDefault();
    event.stopPropagation();
    cancel();
  }
</script>

<svelte:window onresize={place} />

<details class="relative" bind:open name="pdf-colour-field" ontoggle={place}>
  <summary
    bind:this={trigger}
    onkeydown={key}
    aria-label={label === "Colour" ? label : `${label} colour`}
    title={label}
    aria-controls={popupId}
    aria-disabled={disabled}
    onclick={event => {
      if (disabled) event.preventDefault();
    }}
    class="flex cursor-pointer list-none flex-col gap-0.5 rounded-lg px-0.5 focus-visible:ring-2 focus-visible:ring-(--nk-cyan)"
  >
    {#if !compact}
      <span class="px-0.5 text-xs font-medium tracking-[0.02em] text-white/50"
        >{label}</span
      >
    {/if}
    <span
      class={compact
        ? "flex size-9 items-center justify-center"
        : "flex min-h-9 items-center"}
    >
      <ColourSwatch {value} {ring} size={28} />
    </span>
  </summary>
  {#if open}
    <div
      bind:this={popup}
      use:portal
      data-shape-ui
      data-shape-color-popup
      id={popupId}
      role="dialog"
      tabindex="-1"
      aria-label={`${label} colour choices`}
      onkeydown={key}
      style:left={`${left}px`}
      style:top={`${top}px`}
      style:max-height={`${maxHeight}px`}
      style:--dock-button="44px"
      class="fixed z-[200] w-max max-w-[calc(100vw-16px)] overflow-y-auto rounded-xl border border-(--nk-hairline) bg-[rgb(6_8_12)] p-2"
    >
      <DockColourPanel
        bind:this={panel}
        kind="highlight"
        current={value}
        {swatches}
        {clearLabel}
        onPick={onChange}
        onAdjust={onChange}
        onBegin={() => (before = value)}
        onRevert={revert}
        onClear={() => onClear?.()}
        onClose={finish}
      />
    </div>
  {/if}
</details>
