<script lang="ts">
  import type { FieldItem } from "$lib/components/Field/types";
  import { photoLike, type World } from "./poses";
  import { placeSignals, type ProducerId } from "./signals.svelte";
  import { ensureVisual, visualOf } from "./subject.svelte";

  let {
    item,
    world,
    reading,
    only,
  }: {
    item: FieldItem;
    world: World;
    reading: boolean;
    only?: ProducerId;
  } = $props();

  const preview = $derived(only ?? placeSignals.producer);
  const reads = $derived(world.analysis.reads(item.id));
  const visual = $derived(visualOf(item.id));
  const isPhoto = $derived(photoLike(item));
  const lit = (id: ProducerId) =>
    only
      ? only === id && world.analysis.on(id)
      : preview
        ? preview === id
        : world.analysis.on(id);

  const colorOn = $derived(isPhoto && lit("color"));
  const wordsOn = $derived(lit("ocr") && (reads?.words.length ?? 0) > 0);
  const tagsOn = $derived(
    lit("tag_synthesis") && (reads?.tags.length ?? 0) > 0,
  );

  $effect(() => {
    if (isPhoto && colorOn) ensureVisual(item.memory);
  });
</script>

<div class="fxbox">
  {#if reading && !preview}
    <div class="ring"></div>
    <div class="scan"><div class="beam"></div></div>
  {/if}

  {#if isPhoto}
    <div class="sws" class:on={colorOn && !!visual}>
      {#each visual?.colors ?? [] as color, i (i)}
        <i class="sw" style="--i:{i};--dx:{(i - 1) * 24}px;--c:{color}"></i>
      {/each}
    </div>
  {/if}

  {#if reads && reads.words.length}
    <div class="ocr" class:on={wordsOn}>
      <i class="trace" style="--i:0;top:38%;width:64%"></i>
      <i class="trace" style="--i:1;top:50%;width:52%"></i>
      <i class="trace" style="--i:2;top:62%;width:58%"></i>
      <p class="plate">
        {#each reads.words as word, i (i)}<span style="--i:{i}">{word}</span
          >{/each}
      </p>
    </div>
  {/if}

  {#if reads && reads.tags.length}
    <div class="tags" class:on={tagsOn}>
      {#each reads.tags as tag, i (tag)}
        <span style="--i:{i}">{tag}</span>
      {/each}
    </div>
  {/if}
</div>

<style>
  .fxbox {
    position: absolute;
    inset: 0;
  }

  .ring {
    position: absolute;
    inset: -3px;
    border-radius: 14px;
    box-shadow: 0 0 0 1.5px rgb(127 208 240 / 0.75);
  }

  .scan {
    position: absolute;
    inset: 0;
    overflow: hidden;
    border-radius: 12px;
  }

  .beam {
    height: 100%;
    background: linear-gradient(
      to bottom,
      transparent,
      rgb(127 208 240 / 0.28) 88%,
      rgb(191 230 246 / 0.9) 100%
    );
    transform: translateY(-100%);
    animation: scan 1.3s linear infinite;
  }

  @keyframes scan {
    to {
      transform: translateY(100%);
    }
  }

  .sws {
    position: absolute;
    left: 50%;
    bottom: -6px;
    pointer-events: none;
  }

  .sw {
    position: absolute;
    left: -9px;
    bottom: 0;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    background: var(--c);
    box-shadow:
      0 0 0 1.5px rgb(9 9 11 / 0.9),
      0 2px 10px color-mix(in srgb, var(--c) 55%, transparent);
    opacity: 0;
    transform: translate(0, -44px) scale(0.1);
    transition:
      transform 240ms ease-in,
      opacity 200ms ease-in;
  }

  .on > .sw {
    opacity: 1;
    transform: translate(var(--dx), 0) scale(1);
    transition:
      transform 620ms cubic-bezier(0.2, 1.2, 0.35, 1) calc(var(--i) * 90ms),
      opacity 300ms ease-out calc(var(--i) * 90ms);
  }

  .ocr {
    position: absolute;
    inset: 0;
  }

  .trace {
    position: absolute;
    left: 14%;
    height: 1px;
    background: linear-gradient(
      90deg,
      rgb(127 208 240 / 0.7),
      rgb(127 208 240 / 0.15)
    );
    transform: scaleX(0);
    transform-origin: left center;
    opacity: 0;
    transition:
      transform 180ms ease-in,
      opacity 180ms ease-in;
  }

  .ocr.on .trace {
    transform: scaleX(1);
    opacity: 0.8;
    transition:
      transform 640ms cubic-bezier(0.3, 0.8, 0.3, 1) calc(var(--i) * 140ms),
      opacity 400ms ease-out calc(var(--i) * 140ms);
  }

  .plate {
    position: absolute;
    left: 50%;
    bottom: calc(100% + 9px);
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 1px 5px;
    width: max-content;
    max-width: 132%;
    margin: 0;
    padding: 5px 11px 6px;
    border-radius: 8px;
    font-family: var(--font-serif);
    font-size: 13.5px;
    line-height: 1.3;
    color: rgb(255 255 255 / 0.96);
    background: rgb(11 15 22 / 0.88);
    box-shadow:
      0 0 0 1px rgb(255 255 255 / 0.1),
      0 10px 22px rgb(0 0 0 / 0.5);
    opacity: 0;
    transform: translate(-50%, 54px) scale(0.78);
    transition:
      opacity 160ms ease-in,
      transform 160ms ease-in;
  }

  .ocr.on .plate {
    opacity: 1;
    transform: translate(-50%, 0) scale(1);
    transition:
      opacity 320ms ease-out 260ms,
      transform 640ms cubic-bezier(0.2, 0.9, 0.3, 1) 260ms;
  }

  .plate span {
    opacity: 0;
    transform: translateY(14px);
    transition:
      opacity 140ms ease-in,
      transform 140ms ease-in;
  }

  .ocr.on .plate span {
    opacity: 1;
    transform: translateY(0);
    transition:
      opacity 280ms ease-out calc(380ms + var(--i) * 70ms),
      transform 560ms cubic-bezier(0.2, 0.9, 0.3, 1)
        calc(380ms + var(--i) * 70ms);
  }

  .tags {
    position: absolute;
    left: 8px;
    bottom: 8px;
    display: flex;
    gap: 4px;
  }

  .tags span {
    padding: 2px 8px;
    border-radius: 999px;
    font-size: 10.5px;
    line-height: 1.3;
    color: var(--nk-cyan-soft);
    background: rgb(9 20 30 / 0.92);
    box-shadow: 0 0 0 1px rgb(127 208 240 / 0.35);
    opacity: 0;
    transform: translateY(-16px);
    transition:
      opacity 180ms ease-in,
      transform 180ms ease-in;
  }

  .tags.on span {
    opacity: 1;
    transform: translateY(0);
    transition:
      opacity 300ms ease-out calc(var(--i) * 120ms),
      transform 520ms cubic-bezier(0.2, 1.3, 0.4, 1) calc(var(--i) * 120ms);
  }

  @media (prefers-reduced-motion: reduce) {
    .beam {
      animation: none;
      transform: translateY(0);
    }
  }
</style>
