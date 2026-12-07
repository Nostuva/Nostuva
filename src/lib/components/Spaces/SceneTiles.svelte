<script lang="ts">
  import { asset } from "$app/paths";
  import { SPACE_BACKDROPS, type SpaceBackdrop } from "$lib/spaces/backdrops";

  let {
    value,
    onchange,
    columns = 3,
  }: {
    value: SpaceBackdrop;
    onchange: (next: SpaceBackdrop) => void;
    columns?: number;
  } = $props();

  function move(event: KeyboardEvent, index: number) {
    const step =
      event.key === "ArrowRight" || event.key === "ArrowDown"
        ? 1
        : event.key === "ArrowLeft" || event.key === "ArrowUp"
          ? -1
          : 0;
    if (!step) return;
    event.preventDefault();
    const next =
      SPACE_BACKDROPS[
        (index + step + SPACE_BACKDROPS.length) % SPACE_BACKDROPS.length
      ];
    onchange(next.id);
    const group = (event.currentTarget as HTMLElement).parentElement;
    group
      ?.querySelector<HTMLElement>(`[data-scene="${next.id}"]`)
      ?.focus({ preventScroll: true });
  }
</script>

<div
  class="tiles"
  role="radiogroup"
  aria-label="Scene"
  style:--columns={columns}
>
  {#each SPACE_BACKDROPS as scene, index (scene.id)}
    {@const current = value === scene.id}
    <button
      type="button"
      role="radio"
      aria-checked={current}
      tabindex={current ? 0 : -1}
      data-scene={scene.id}
      class="tile"
      class:current
      onclick={() => onchange(scene.id)}
      onkeydown={event => move(event, index)}
    >
      <span class="thumb">
        {#if scene.still}
          <img src={asset(scene.still)} alt="" draggable="false" />
        {:else}
          <span class="mini" aria-hidden="true">
            <i style:--x="12%" style:--y="18%" style:--r="-6deg"></i>
            <i style:--x="40%" style:--y="38%" style:--r="4deg"></i>
            <i style:--x="62%" style:--y="12%" style:--r="9deg"></i>
          </span>
        {/if}
      </span>
      <span class="label">{scene.label}</span>
    </button>
  {/each}
</div>

<style>
  .tiles {
    display: grid;
    grid-template-columns: repeat(var(--columns), minmax(0, 1fr));
    gap: 8px;
  }

  .tile {
    display: flex;
    flex-direction: column;
    gap: 5px;
    min-width: 0;
    text-align: left;
    color: rgb(255 255 255 / 0.6);
    font-size: 0.75rem;
    cursor: pointer;
    outline: none;
  }

  .thumb {
    position: relative;
    display: block;
    aspect-ratio: 4 / 3;
    overflow: hidden;
    border-radius: 9px;
    background: rgb(9 9 11);
    box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.1);
    transition: box-shadow 150ms ease;
  }

  .thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    opacity: 0.85;
  }

  .thumb::after {
    content: "";
    position: absolute;
    inset: 0;
    border-radius: inherit;
    pointer-events: none;
  }

  .tile.current .thumb {
    box-shadow: 0 0 0 1px rgb(127 208 240 / 0.25);
  }

  .tile.current .thumb::after {
    box-shadow: inset 0 0 0 2px var(--nk-cyan);
  }

  .tile.current {
    color: rgb(255 255 255 / 0.95);
  }

  .tile:focus-visible .thumb {
    outline: 2px solid var(--nk-cyan);
    outline-offset: 2px;
  }

  .mini i {
    position: absolute;
    left: var(--x);
    top: var(--y);
    width: 34%;
    height: 48%;
    border-radius: 4px;
    border: 1px solid rgb(150 190 220 / 0.25);
    background: rgb(20 30 44);
    transform: rotate(var(--r));
  }

  .label {
    min-height: 1em;
    padding-inline: 1px;
    overflow-wrap: anywhere;
  }
</style>
