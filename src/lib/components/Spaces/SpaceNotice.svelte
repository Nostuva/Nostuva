<script lang="ts">
  import { spaceNotice } from "$lib/spaces/notice.svelte";
  import { keyboardInset } from "$lib/runes/keyboardInset.svelte";
</script>

{#if spaceNotice.current}
  <div
    class="space-notice"
    role="status"
    style:bottom="{Math.max(90, keyboardInset.height + 12)}px"
  >
    <div>
      <span>{spaceNotice.current.title}</span>{#if spaceNotice.current.detail}<p
          class="mt-1 max-w-sm text-xs text-white/75"
        >
          {spaceNotice.current.detail}
        </p>{/if}
    </div>
    {#if spaceNotice.current.label}<button
        type="button"
        onclick={() => {
          void spaceNotice.act();
        }}>{spaceNotice.current.label}</button
      >{/if}
  </div>
{/if}

<style>
  .space-notice {
    position: fixed;
    left: 50%;
    translate: -50% 0;
    z-index: 100;
    display: flex;
    align-items: center;
    gap: 18px;
    width: max-content;
    max-width: calc(100vw - 32px);
    padding: 12px 18px;
    border-radius: 999px;
    background: #06080c;
    color: #f0f3f6;
    font-size: 0.8125rem;
    box-shadow: 0 10px 32px rgb(0 0 0 / 0.35);
  }
  button {
    color: #8cddff;
    min-height: 24px;
  }
  button:focus-visible {
    outline: 1px solid currentColor;
    outline-offset: 4px;
  }
</style>
