<script lang="ts">
  import type { Snippet } from "svelte";
  import { useLayer } from "$lib/runes/layers.svelte";

  interface Props {
    open: boolean;
    onClose: () => void;
    position?: "right" | "left";
    children: Snippet;
  }

  let { open, onClose, position = "right", children }: Props = $props();

  // Panel slides in and fades without filter-based compositing.
  function panelIn(node: Element) {
    const dir = position === "right" ? 1 : -1;
    return {
      duration: 580,
      css: (t: number) => {
        const eased = 1 - Math.pow(1 - t, 3);
        const tx = (1 - eased) * 72 * dir;
        return `opacity: ${eased}; transform: translateX(${tx}px);`;
      },
    };
  }

  function panelOut(node: Element) {
    const dir = position === "right" ? 1 : -1;
    return {
      duration: 340,
      css: (t: number) => {
        const eased = 1 - Math.pow(1 - t, 2);
        const tx = (1 - eased) * 72 * dir;
        return `opacity: ${eased}; transform: translateX(${tx}px);`;
      },
    };
  }

  // Backdrop: pure opacity — no backdrop-filter.
  function backdropIn(node: Element) {
    return { duration: 320, css: (t: number) => `opacity: ${t};` };
  }

  function backdropOut(node: Element) {
    return { duration: 260, css: (t: number) => `opacity: ${t};` };
  }

  function handleBackdropClick(e: MouseEvent) {
    if (e.target === e.currentTarget) onClose();
  }

  useLayer(
    "sheet",
    () => open,
    () => onClose(),
  );
</script>

{#if open}
  <div class="fixed inset-0 z-40">
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <div
      class="absolute inset-0 bg-black/25"
      role="button"
      tabindex="-1"
      onclick={handleBackdropClick}
      in:backdropIn
      out:backdropOut
    ></div>

    <div
      class="panel-shell pointer-events-auto absolute inset-y-0 flex w-full max-w-sm flex-col overflow-y-auto
        {position === 'right' ? 'right-0 border-l' : 'left-0 border-r'}
        border-white/6"
      role="complementary"
      in:panelIn
      out:panelOut
    >
      {@render children()}
    </div>
  </div>
{/if}

<style>
  .panel-shell {
    padding-top: var(--app-safe-area-top);
    padding-bottom: var(--app-safe-area-bottom);
    background: var(--nk-surface-sheet);
    box-shadow:
      0 0 0 1px rgba(127, 208, 240, 0.07),
      -12px 0 48px rgba(0, 0, 0, 0.55),
      inset 1px 0 0 rgba(127, 208, 240, 0.05);
  }
</style>
