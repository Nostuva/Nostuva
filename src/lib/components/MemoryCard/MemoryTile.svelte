<script lang="ts">
  import { cubicOut } from "svelte/easing";
  import { fly } from "svelte/transition";
  import Icon from "$lib/components/Icon.svelte";
  import { bookmark } from "$icons";
  import { masonry } from "$lib/attachments";
  import { lift } from "$lib/components/Field/lift.svelte";
  import { focusMoveFor } from "$lib/runes/gridFocus";
  import { getMemoryGrid } from "$lib/runes/memoryGrid.svelte";
  import { viewTransitionTarget } from "$lib/runes/viewTransitionTarget.svelte";
  import type {
    PlacedTile,
    VirtualMasonry,
  } from "$lib/runes/virtualMasonry.svelte";
  import type { Memory } from "$types";
  import LockedCard from "./LockedCard.svelte";
  import NoteCard from "./NoteCard.svelte";
  import { cardRenderers } from "./registry";

  const ANIMATED_CARDS = 24;
  const prefersReducedMotion =
    typeof window !== "undefined" &&
    window.matchMedia("(prefers-reduced-motion: reduce)").matches;

  let {
    memory,
    index = 0,
    href,
    onOpen,
    openable = true,
    preloadData = true,
    locked = false,
    badge,
    cornerBadge,
    dimmed = false,
    highlighted = false,
    placement,
    virtual,
    arrives = true,
  }: {
    memory: Memory;
    index?: number;
    href?: string;
    onOpen?: (event: MouseEvent) => void;
    openable?: boolean;
    preloadData?: boolean;
    locked?: boolean;
    badge?: string;
    cornerBadge?: string;
    dimmed?: boolean;
    highlighted?: boolean;
    /** Position given by a virtual grid; without it the tile packs itself. */
    placement?: PlacedTile;
    virtual?: VirtualMasonry;
    /** Whether the tile may play its arrival animation when it mounts. */
    arrives?: boolean;
  } = $props();

  const grid = getMemoryGrid();
  const selecting = $derived(grid.selection.active);
  const selected = $derived(grid.selection.has(memory.id));
  const Card = $derived(
    locked ? LockedCard : (cardRenderers[memory.type] ?? NoteCard),
  );
  const animate = $derived(
    arrives && index < ANIMATED_CARDS && !prefersReducedMotion,
  );

  function arrive(node: Element) {
    if (!animate || lift.phase === "back") return { duration: 0 };
    return fly(node, {
      y: 16,
      duration: 500,
      easing: cubicOut,
      delay: index < 12 ? index * 30 : 0,
    });
  }
  const radius = $derived(
    grid.variant === "standard"
      ? "rounded-(--nk-radius-card)"
      : "rounded-(--nk-radius-compact)",
  );
  const hasOwnTransition = $derived(
    memory.type === "image" || memory.type === "video",
  );

  function handlePointerDown() {
    if (selecting || memory.type !== "note") return;
    void import("$lib/components/Note/Editor.svelte");
  }

  function handleClick(event: MouseEvent) {
    if (grid.handleClick(event, memory)) return;
    if (!openable) {
      event.preventDefault();
      grid.openMenuFromClick(memory, event.currentTarget as HTMLElement, event);
      return;
    }
    grid.rememberList();
    onOpen?.(event);
  }

  function handleKeydown(event: KeyboardEvent) {
    if (event.defaultPrevented || event.isComposing) return;
    const move = focusMoveFor(event);
    if (!move) return;
    event.preventDefault();
    grid.moveFocus(memory.id, move);
  }
</script>

<div
  class={[
    "memory-card relative mb-2",
    radius,
    cornerBadge && "bg-(--nk-surface)",
    selected && "ring-2 ring-white/60",
    dimmed && "opacity-45",
    highlighted && "ring-1 ring-cyan-300/75",
  ]}
  data-memory-id={memory.id}
  data-memory-type={memory.type}
  data-memory-index={String(index)}
  style:position={placement ? "absolute" : undefined}
  style:left={placement ? "0" : undefined}
  style:right={placement ? "0" : undefined}
  style:top={placement ? "0" : undefined}
  style:grid-column={placement ? `1 / ${1 + placement.columns}` : undefined}
  style:translate={placement ? `${placement.x}px ${placement.y}px` : undefined}
  {@attach virtual
    ? virtual.measure(memory.id)
    : masonry({ rowHeight: 1, gap: 0 })}
>
  <a
    href={openable ? (href ?? `/${memory.id}`) : undefined}
    tabindex={openable ? undefined : 0}
    draggable="false"
    data-sveltekit-preload-code={openable ? "viewport" : undefined}
    data-sveltekit-preload-data={openable
      ? preloadData
        ? "tap"
        : "off"
      : undefined}
    role={selecting ? "checkbox" : openable ? undefined : "button"}
    aria-checked={selecting ? selected : undefined}
    aria-haspopup={selecting ? undefined : "menu"}
    style:view-transition-name={hasOwnTransition
      ? undefined
      : viewTransitionTarget.nameFor(memory.id)}
    in:arrive
    onpointerdown={handlePointerDown}
    onclick={handleClick}
    onkeydown={handleKeydown}
    {@attach grid.activation(memory)}
    class={[
      "block scroll-mt-16 scroll-mb-24 focus-visible:ring-2 focus-visible:ring-white/20 focus-visible:outline-none",
      radius,
    ]}
  >
    {#if selecting}
      <span
        class={[
          "absolute top-1.5 right-1.5 z-10 flex size-[1.125rem] items-center justify-center rounded-full border text-[0.625rem] font-bold transition-colors duration-150",
          selected
            ? "border-white/50 bg-white/25 text-white"
            : "border-white/25 bg-black/30 text-transparent",
        ]}
        aria-hidden="true">✓</span
      >
    {:else if memory.is_pinned}
      <Icon
        icon={bookmark}
        class="absolute top-2 right-2 z-10 size-3.5 text-(--nk-amber)/75 drop-shadow-[0_1px_2px_rgba(0,0,0,0.6)]"
      />
    {/if}
    {#if cornerBadge}<div class="flex justify-end px-2 pt-2">
        <span
          class="rounded-md bg-black/85 px-2 py-1 text-[0.6875rem] text-white"
          >{cornerBadge}</span
        >
      </div>{/if}
    <Card {memory} variant={grid.variant} />
    {#if badge}
      <p class="px-3 pt-1.5 pb-2 text-[0.6875rem] text-white/50">{badge}</p>
    {/if}
  </a>
</div>
