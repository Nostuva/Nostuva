<script lang="ts">
  import { blockParts, blockText } from "$lib/search/blocks";
  import type { Block } from "$lib/types";
  import Glyph from "./Glyph.svelte";
  import { isImeKey } from "./searchKeyboard";

  let {
    id,
    block,
    label = null,
    selected,
    opened,
    onopen,
    onremove,
  }: {
    id: string;
    block: Block;
    label?: string | null;
    selected: boolean;
    opened: boolean;
    onopen: () => void;
    onremove: (restoreFocus?: boolean) => void;
  } = $props();

  const parts = $derived(blockParts(block));
  const text = $derived(blockText(block));

  function keepFocus(event: Event) {
    event.preventDefault();
  }

  function onKeydown(event: KeyboardEvent) {
    if (
      isImeKey(event) ||
      event.ctrlKey ||
      event.metaKey ||
      event.altKey ||
      (event.repeat && event.key === "Backspace") ||
      (event.key !== "Backspace" && event.key !== "Delete")
    )
      return;
    event.preventDefault();
    onremove(true);
  }
</script>

<span class="block" data-selected={selected} data-kind={block.kind}>
  <button
    type="button"
    {id}
    class="body"
    tabindex="-1"
    aria-haspopup="listbox"
    aria-expanded={opened}
    aria-label="Edit {text}"
    onmousedown={keepFocus}
    onclick={onopen}
    onkeydown={onKeydown}
  >
    <span class="mark">{parts.mark}</span><span class="value"
      >{label ?? parts.value}</span
    >
  </button>
  <button
    type="button"
    class="remove"
    tabindex="-1"
    aria-label="Remove {text}"
    onmousedown={keepFocus}
    onclick={() => onremove()}
    onkeydown={onKeydown}
  >
    <Glyph name="close" size={11} />
  </button>
</span>

<style>
  .block {
    display: flex;
    flex: none;
    max-width: 220px;
    height: 24px;
    align-items: center;
    border-radius: 8px;
    background: rgb(255 255 255 / 0.09);
    font-size: 13px;
    color: rgb(255 255 255 / 0.9);
    transition: background-color 120ms;
  }

  .block[data-selected="true"] {
    background: rgb(127 208 240 / 0.2);
    box-shadow: inset 0 0 0 1.5px var(--nk-cyan);
  }

  .body {
    display: flex;
    min-width: 0;
    height: 100%;
    align-items: center;
    padding: 0 2px 0 8px;
    white-space: nowrap;
    cursor: pointer;
  }

  .mark {
    color: rgb(255 255 255 / 0.5);
  }

  .value {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .remove {
    position: relative;
    display: grid;
    width: 20px;
    height: 100%;
    flex: none;
    place-items: center;
    color: rgb(255 255 255 / 0.55);
  }

  .remove::after {
    content: "";
    position: absolute;
    inset: -6px -4px;
  }

  .remove:hover {
    color: white;
  }

  @media (hover: none) {
    .block {
      height: 28px;
    }

    .remove {
      width: 24px;
    }
  }
</style>
