<script lang="ts">
  import { onMount, type Snippet } from "svelte";
  import { placeById, type PlaceId } from "$lib/settings/places";
  import { fieldShows } from "./deep/gaps";
  import PlaceField from "./PlaceField.svelte";
  import PlaceIndex from "./PlaceIndex.svelte";
  import OpenPage from "./writing/OpenPage.svelte";
  import { placeFocus } from "./placeFocus.svelte";

  interface Props {
    place: PlaceId | null;
    children: Snippet;
  }

  let { place, children }: Props = $props();

  const SIDE_BY_SIDE = "(min-width: 1024px)";

  let main = $state<HTMLElement>();
  let index = $state<HTMLElement>();
  let deepLayer = $state<HTMLElement>();
  let parked = $state(false);
  let wide = $state(matchMedia(SIDE_BY_SIDE).matches);
  const fieldPlace = $derived(place ?? "index");
  const hover = $derived(place ? null : placeFocus.hovered);

  onMount(() => {
    const query = matchMedia(SIDE_BY_SIDE);
    const sync = () => (wide = query.matches);
    sync();
    query.addEventListener("change", sync);
    return () => query.removeEventListener("change", sync);
  });

  $effect(() => {
    void place;
    main?.scrollTo({ top: 0 });
  });

  $effect(() => {
    const scroller = place ? main : index;
    if (wide || !scroller) {
      parked = false;
      return;
    }
    let frame = 0;
    const measure = () => {
      if (frame) return;
      frame = requestAnimationFrame(() => {
        frame = 0;
        parked = !fieldShows(scroller);
      });
    };
    const observer = new ResizeObserver(measure);
    observer.observe(scroller);
    for (const child of scroller.children) observer.observe(child);
    scroller.addEventListener("scroll", measure, { passive: true });
    measure();
    return () => {
      cancelAnimationFrame(frame);
      observer.disconnect();
      scroller.removeEventListener("scroll", measure);
    };
  });
</script>

<div class="places" data-place={place ?? "index"}>
  {#if wide}
    <div class="places-field" aria-hidden="true">
      <PlaceField place={fieldPlace} {hover} />
    </div>
  {:else}
    <div
      class="places-deep"
      aria-hidden="true"
      data-parked={parked || place === "writing"}
      bind:this={deepLayer}
    >
      <PlaceField
        place={fieldPlace}
        {hover}
        mode="deep"
        scope={() => deepLayer ?? null}
      />
    </div>
  {/if}
  {#if place === "writing"}
    <div class="places-writing"><OpenPage /></div>
  {/if}
  <aside class="places-index" aria-label="Settings" bind:this={index}>
    {#if place}
      <button
        type="button"
        class="places-skip"
        onclick={() => main?.focus({ preventScroll: true })}
      >
        Skip to {placeById(place).label}
      </button>
    {/if}
    <PlaceIndex current={place} />
  </aside>
  <main class="places-main" tabindex="-1" bind:this={main}>
    {@render children()}
  </main>
</div>

<style>
  .places {
    --places-ground: #0e1015;
    --places-index-ground: #0b0c10;
    --places-edge: rgb(150 190 220 / 0.1);
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    height: 100dvh;
    overflow: hidden;
    background: var(--places-ground);
    color: rgb(255 255 255 / 0.9);
  }

  .places-field {
    display: none;
  }

  .places-index,
  .places-main {
    position: relative;
    grid-row: 1;
    grid-column: 1;
    min-width: 0;
    height: 100%;
    overflow-y: auto;
    overscroll-behavior: contain;
    scrollbar-width: thin;
    scrollbar-color: rgb(255 255 255 / 0.18) transparent;
    padding: calc(var(--app-safe-area-top) + var(--app-top-gap)) 1.25rem
      calc(6rem + var(--app-keyboard-inset-height, 0px));
    padding-left: max(1.25rem, var(--app-safe-area-left));
    padding-right: max(1.25rem, var(--app-safe-area-right));
  }

  .places-skip {
    position: absolute;
    left: 1rem;
    top: 0.5rem;
    z-index: 1;
    padding: 0.5rem 0.75rem;
    border-radius: var(--nk-radius-inner);
    background: var(--places-ground);
    color: var(--nk-cyan);
    font-size: 0.8125rem;
    transform: translateY(-200%);
  }

  .places-skip:focus-visible {
    transform: none;
    outline: 2px solid var(--nk-cyan);
    outline-offset: 2px;
  }

  .places-main:focus {
    outline: none;
  }

  .places[data-place="index"] .places-main,
  .places:not([data-place="index"]) .places-index {
    display: none;
  }

  @media (max-width: 1023.98px) {
    .places {
      --ground: 10 12 17;
      --ground-alpha: 0.9;
      --fade: 1.75rem;
      --gap: 1.5rem;
      --inline-start: max(1.25rem, var(--app-safe-area-left));
      --inline-end: max(1.25rem, var(--app-safe-area-right));
    }

    .places-skip {
      display: none;
    }

    .places-deep {
      position: absolute;
      inset: 0;
      z-index: 0;
      overflow: hidden;
      pointer-events: none;
    }

    .places-deep[data-parked="true"] {
      transform: translate3d(0, -110%, 0);
    }

    .places-writing {
      position: absolute;
      inset: 0 0 auto;
      height: 42%;
      z-index: 0;
    }

    .places[data-place="writing"] .places-main {
      position: absolute;
      inset: auto 0 0;
      height: 58%;
      background: linear-gradient(
        to bottom,
        rgb(10 12 17 / 0) 0,
        rgb(10 12 17 / 0.9) 1.75rem,
        rgb(10 12 17 / 0.96) 100%
      );
    }

    .places-index,
    .places-main {
      z-index: 1;
      padding-inline: 0;
      background: transparent;
    }

    .places-main :global(.place-head),
    .places-main :global(.place-body > *),
    .places-index :global(.place-index > *) {
      --fade-top: var(--fade);
      --fade-bottom: var(--fade);
      position: relative;
      isolation: isolate;
      margin: 0;
      padding: var(--fade) var(--inline-end) var(--fade) var(--inline-start);
    }

    .places-main :global(.place-body > * + *),
    .places-index :global(.place-index > * + *) {
      margin-top: var(--gap);
    }

    .places-main :global(.place-head),
    .places-index :global(.place-index > header) {
      --fade-bottom: 0px;
    }

    .places-main :global(.place-body > :first-child),
    .places-index :global(.place-index > :nth-child(2)) {
      --fade-top: 0px;
      margin-top: 0;
    }

    .places-main :global(.place-head)::before,
    .places-main :global(.place-body > *)::before,
    .places-index :global(.place-index > *)::before {
      content: "";
      position: absolute;
      inset: 0;
      z-index: -1;
      pointer-events: none;
      background: linear-gradient(
        to bottom,
        rgb(var(--ground) / 0) 0,
        rgb(var(--ground) / var(--ground-alpha)) var(--fade-top),
        rgb(var(--ground) / var(--ground-alpha)) calc(100% - var(--fade-bottom)),
        rgb(var(--ground) / 0) 100%
      );
      opacity: calc(1 - 0.134 * var(--surge, 0));
    }

    .places :global(.place-box) {
      background: transparent;
      box-shadow: none;
    }

    .places :global([class*="text-white/3"]),
    .places :global([class*="text-white/4"]),
    .places :global([class*="text-white/5"]),
    .places :global([class*="text-white/6"]),
    .places :global(.nk-meta),
    .places :global(.nk-label) {
      color: rgb(255 255 255 / 0.72);
    }

    .places :global(.nk-body) {
      color: rgb(255 255 255 / 0.78);
    }

    .places-deep
      :global(
        .face
          :is(
            p,
            span,
            h1,
            h2,
            h3,
            h4,
            h5,
            h6,
            strong,
            em,
            b,
            li,
            dt,
            dd,
            time,
            a,
            small,
            blockquote,
            figcaption,
            label
          )
      ) {
      opacity: 0;
    }
  }

  @media (min-width: 1024px) {
    .places {
      --index-width: 21rem;
      --main-width: 26.5rem;
      grid-template-columns: var(--index-width) var(--main-width) minmax(
          0,
          1fr
        );
    }

    .places[data-place="index"] {
      grid-template-columns: var(--index-width) minmax(0, 1fr);
    }

    .places-field,
    .places-writing {
      display: block;
      position: relative;
      grid-column: -2 / -1;
      grid-row: 1;
      min-width: 0;
    }

    .places[data-place="writing"] .places-field {
      transform: translate3d(0, -110%, 0);
    }

    .places-index,
    .places-main {
      padding: max(
          2.5rem,
          calc(var(--titlebar-overlay, 0px) + var(--app-top-gap))
        )
        1.5rem 3rem;
    }

    .places-index,
    .places:not([data-place="index"]) .places-index {
      display: block;
      grid-column: 1;
      background: var(--places-index-ground);
      border-right: 1px solid var(--places-edge);
    }

    .places-main {
      grid-column: 2;
      background: var(--places-ground);
      border-right: 1px solid var(--places-edge);
    }

    .places[data-place="index"] .places-main {
      display: none;
    }
  }
</style>
