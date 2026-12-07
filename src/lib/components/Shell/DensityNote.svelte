<script lang="ts">
  import { fade } from "svelte/transition";
  import { motionMs } from "./motion";
  import { shellUi } from "./panelState.svelte";

  let { phone }: { phone: boolean } = $props();
</script>

{#if shellUi.densityNote && !shellUi.panel}
  <p
    class="note"
    data-placement={phone ? "phone" : "desktop"}
    role="status"
    transition:fade={{ duration: motionMs(140) }}
  >
    {shellUi.densityNote}
  </p>
{/if}

<style>
  .note {
    pointer-events: none;
    position: fixed;
    z-index: 72;
    left: 50%;
    translate: -50% 0;
    border-radius: 9999px;
    background: #1b1d23;
    padding: 6px 14px;
    font-size: 13px;
    color: rgb(255 255 255 / 0.9);
    box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.1);
  }

  .note[data-placement="desktop"] {
    top: 58px;
  }

  .note[data-placement="phone"] {
    bottom: calc(var(--app-safe-area-bottom) + 80px);
  }
</style>
