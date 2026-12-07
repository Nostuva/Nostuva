<script lang="ts">
  import type { Snippet } from "svelte";

  interface Props {
    label?: string;
    kind?: string;
    hint?: string;
    children: Snippet;
  }

  let { label, kind, hint, children }: Props = $props();
</script>

<section class="group" data-kind={kind}>
  {#if label}<h3 class="label">{label}</h3>{/if}
  {#if hint}<p class="hint">{hint}</p>{/if}
  <div class="row">{@render children()}</div>
</section>

<style>
  .group {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin-top: 14px;
  }

  .group:first-child {
    margin-top: 2px;
  }

  .label {
    margin: 0;
    padding-inline: 2px;
    color: rgb(255 255 255 / 0.5);
    font-family: var(--font-sans);
    font-size: 0.75rem;
    font-weight: 500;
    letter-spacing: 0.02em;
  }

  .hint {
    margin: 0;
    padding-inline: 2px;
    color: rgb(255 255 255 / 0.5);
    font-size: 0.75rem;
    line-height: 1.4;
  }

  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 2px;
    margin-inline: -4px;
  }
</style>
