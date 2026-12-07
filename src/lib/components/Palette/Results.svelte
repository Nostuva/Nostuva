<script lang="ts">
  import { tick } from "svelte";
  import { search } from "../Shell/search.svelte";
  import { palette } from "./paletteState.svelte";
  import Row from "./Row.svelte";

  let scroller = $state<HTMLElement>();

  const starts = $derived(
    palette.sections.map((section, position) =>
      palette.sections
        .slice(0, position)
        .reduce((total, earlier) => total + earlier.entries.length, 0),
    ),
  );

  $effect(() => {
    const index = search.cursor;
    if (!search.panel || index < 0) return;
    void tick().then(() => {
      scroller
        ?.querySelector(`#palette-item-${index}`)
        ?.scrollIntoView({ block: "nearest" });
    });
  });
</script>

<div
  bind:this={scroller}
  id="search-popup"
  class="scroller"
  role="listbox"
  aria-label={search.commands ? "Commands" : "Everything"}
>
  {#each palette.sections as section, position (section.id)}
    <section class="group" data-group={section.id}>
      <h3 class="nk-label">{section.title}</h3>
      <ul class="rows" role="presentation">
        {#each section.entries as entry, offset (entry.id)}
          <Row
            {entry}
            index={starts[position] + offset}
            active={search.cursor === starts[position] + offset}
          />
        {/each}
      </ul>
    </section>
  {:else}
    <p class="empty">Nothing matches</p>
  {/each}
</div>

<style>
  .scroller {
    overflow-y: auto;
    overscroll-behavior: contain;
    scrollbar-color: rgb(255 255 255 / 0.18) transparent;
    scrollbar-width: thin;
    max-height: var(--search-results-height, min(calc(100dvh - 150px), 540px));
    padding: 6px 8px 10px;
  }

  .group h3 {
    margin: 10px 8px 4px;
  }

  .rows {
    margin: 0;
    padding: 0;
  }

  .empty {
    margin: 0;
    padding: 18px 10px;
    font-size: 14px;
    color: rgb(255 255 255 / 0.5);
  }
</style>
