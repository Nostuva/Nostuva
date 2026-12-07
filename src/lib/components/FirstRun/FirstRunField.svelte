<script lang="ts">
  import { tick, untrack } from "svelte";
  import { flushMasonry } from "$lib/attachments";
  import {
    GHOST_GONE_AT,
    GhostField,
    ghostDensity,
  } from "$lib/components/Ghost";
  import type { Point } from "$lib/components/Ghost/density";
  import type { Rect } from "$lib/components/Field/types";
  import { opening } from "$lib/components/Opening/state.svelte";
  import { motion } from "$lib/motion/prefs.svelte";
  import { flyFrom, rectOf } from "./flight";
  import { takeStageRect } from "./stageOrigin";

  interface Props {
    memories: readonly { id: string }[];
    searching: boolean;
    light?: number;
  }

  let { memories, searching, light = 0 }: Props = $props();

  const WIDE_ZONES = "[data-ghost-clear], [data-titlebar], [data-dock]";
  const TIGHT_ZONES = ".memory-card, .pinned-tile, [data-composer]";
  const FADE_OUT_MS = 1600;
  const MAX_LANDINGS = 4;
  const DROP_POINT_MS = 10_000;
  const DROP_SIZE = { w: 56, h: 40 };

  let field: ReturnType<typeof GhostField> | undefined = $state();
  let lingering = $state(untrack(() => memories.length < GHOST_GONE_AT));
  let known: Set<string> | null = null;
  let drop: { point: Point; at: number } | null = null;

  const gone = $derived(memories.length >= GHOST_GONE_AT);
  const shown = $derived(!searching && (!gone || lingering));
  const density = $derived(ghostDensity(memories.length));

  export function noteDrop(point: Point) {
    drop = { point, at: performance.now() };
  }

  $effect(() => {
    if (!gone) {
      lingering = true;
      return;
    }
    const timer = setTimeout(() => (lingering = false), FADE_OUT_MS);
    return () => clearTimeout(timer);
  });

  $effect(() => {
    const ids = memories.map(memory => memory.id);
    const hidden = searching;
    untrack(() => {
      const previous = known;
      known = hidden ? null : new Set(ids);
      if (!previous || hidden) return;
      const fresh = ids.filter(id => !previous.has(id));
      if (fresh.length > 0) void land(fresh);
    });
  });

  function nextFrame() {
    return new Promise<void>(resolve => requestAnimationFrame(() => resolve()));
  }

  function takeDropRect(): Rect | null {
    const taken = drop;
    drop = null;
    if (!taken || performance.now() - taken.at > DROP_POINT_MS) return null;
    return {
      x: taken.point.x - DROP_SIZE.w / 2,
      y: taken.point.y - DROP_SIZE.h / 2,
      ...DROP_SIZE,
    };
  }

  function cardOf(id: string) {
    return document.querySelector<HTMLElement>(
      `.memory-card[data-memory-id="${CSS.escape(id)}"]`,
    );
  }

  async function land(ids: string[]) {
    await tick();
    flushMasonry();
    await nextFrame();
    const composer = document.querySelector<HTMLElement>("[data-composer]");
    const stageRect = takeStageRect();
    const origin =
      takeDropRect() ?? stageRect ?? (composer ? rectOf(composer) : null);
    const cards = ids
      .slice(0, MAX_LANDINGS)
      .map(cardOf)
      .filter((card): card is HTMLElement => card !== null);
    const flies = !motion.reduced && origin !== null;
    field?.pulse();
    for (const card of cards) {
      field?.claim(rectOf(card));
      if (flies && origin) flyFrom(card, origin);
    }
    if (flies && stageRect && composer) flyFrom(composer, stageRect);
  }
</script>

{#if shown}
  <GhostField
    bind:this={field}
    clear={WIDE_ZONES}
    tight={TIGHT_ZONES}
    {light}
    {density}
    held={opening.active}
  />
{/if}
