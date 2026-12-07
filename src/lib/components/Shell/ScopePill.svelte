<script lang="ts">
  import { goto } from "$app/navigation";
  import type { Space } from "$lib/db";
  import { backClickHandler } from "$lib/utils";
  import { getSpaceLabel } from "$lib/utils/spaces";
  import SpaceGlyph from "$lib/components/Spaces/SpaceGlyph.svelte";
  import Glyph from "./Glyph.svelte";
  import { search } from "./search.svelte";
  import { shellUi, togglePanel } from "./panelState.svelte";
  import type { ShellContext } from "./types";

  let {
    context,
    scope,
  }: {
    context: ShellContext;
    scope: Space | null;
  } = $props();

  async function leaveScope() {
    const href = await search.hrefFor();
    if (href) void goto(href, { reset: false });
  }
</script>

{#if context.kind === "space"}
  <a
    href="/"
    class="pill back"
    aria-label="Back to the library"
    onclick={backClickHandler("/")}
  >
    <Glyph name="arrowLeft" size={15} />
    <SpaceGlyph space={context.space} />
    <span class="name">{getSpaceLabel(context.space)}</span>
  </a>
{:else}
  <div
    class="pill scope"
    data-scoped={!!scope}
    data-open={shellUi.panel === "scope"}
  >
    <button
      type="button"
      class="main"
      data-panel-anchor="scope"
      aria-haspopup="dialog"
      aria-expanded={shellUi.panel === "scope"}
      aria-label={scope
        ? `Space: ${getSpaceLabel(scope)}. Choose another`
        : "All memories. Choose a space"}
      onclick={() => togglePanel("scope")}
    >
      {#if scope}
        <SpaceGlyph space={scope} />
        <span class="name">{getSpaceLabel(scope)}</span>
      {:else}
        <Glyph name="spaces" size={16} />
        <span class="name">All memories</span>
        <Glyph name="chevronDown" size={13} class="opacity-60" />
      {/if}
    </button>
    {#if scope}
      <button
        type="button"
        class="leave"
        aria-label="Back to all memories"
        title="All memories"
        onclick={leaveScope}
      >
        <Glyph name="close" size={13} />
      </button>
    {/if}
  </div>
{/if}

<style>
  .pill {
    display: flex;
    height: 32px;
    max-width: min(190px, 100%);
    align-items: center;
    border-radius: 9999px;
    color: rgb(255 255 255 / 0.75);
    transition: background-color 120ms;
  }

  .pill:hover,
  .pill[data-open="true"] {
    background: rgb(255 255 255 / 0.09);
  }

  .scope[data-scoped="true"],
  .back {
    background: rgb(255 255 255 / 0.07);
    color: rgb(255 255 255 / 0.92);
  }

  .back {
    gap: 8px;
    padding: 0 14px 0 10px;
    font-size: 13px;
  }

  .main {
    display: flex;
    min-width: 0;
    height: 100%;
    align-items: center;
    gap: 7px;
    border-radius: 9999px;
    padding: 0 11px;
    font-size: 13px;
    white-space: nowrap;
  }

  .scope[data-scoped="true"] .main {
    padding-right: 4px;
  }

  .main:focus-visible,
  .leave:focus-visible,
  .back:focus-visible {
    outline: 2px solid var(--nk-cyan);
  }

  .name {
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .leave {
    display: grid;
    width: 26px;
    height: 26px;
    flex: none;
    place-items: center;
    margin-right: 3px;
    border-radius: 9999px;
    color: rgb(255 255 255 / 0.6);
  }

  .leave:hover {
    background: rgb(255 255 255 / 0.1);
    color: white;
  }
</style>
