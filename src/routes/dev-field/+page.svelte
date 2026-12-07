<script lang="ts">
  import { onMount } from "svelte";
  import { page } from "$app/state";
  import {
    COMPOSITIONS,
    Field,
    cancelLift,
    chooseFieldMemories,
    lift,
    useLeaveGuard,
    type CompositionName,
  } from "$lib/components/Field";
  import { motion } from "$lib/motion/prefs.svelte";
  import type { PageProps } from "./$types";
  import { listMemoriesWithAttachments } from "$lib/db";
  import type { Memory } from "$types";
  import { recordScript, scriptSummary } from "./meter";

  let { data }: PageProps = $props();
  let wholeLibrary = $state.raw<Memory[]>([]);
  void listMemoriesWithAttachments().then(rows => (wholeLibrary = rows));
  const libraryRows = $derived(data.memories ?? wholeLibrary);

  const libraryHref =
    page.url.searchParams.get("grid") === "fake"
      ? "/dev-field/library?grid=fake"
      : "/dev-field/library";

  useLeaveGuard(url => url.pathname === "/dev-field");

  let composition = $state<CompositionName>("drift");
  let spotlight = $state(false);
  let dim = $state(0);
  let labels = $state(false);
  let still = $state(false);
  let readout = $state("");

  const realReduced = motion.reduced;
  const focus = $derived(
    spotlight
      ? chooseFieldMemories(libraryRows)
          .slice(0, 3)
          .map(memory => memory.id)
      : [],
  );

  const arrivedAt = performance.now();
  const LIFT_WINDOW_MS = 1500;

  function onFrame(ms: number) {
    const arriving =
      lift.from !== "" && performance.now() - arrivedAt < LIFT_WINDOW_MS;
    recordScript(arriving ? "lift" : `rest:${composition}`, ms);
  }

  function refreshReadout() {
    const s = scriptSummary(`rest:${composition}`, performance.now() - 5000);
    readout = `${composition}: ${s.count} frames, median ${s.median.toFixed(2)} ms, p95 ${s.p95.toFixed(2)} ms`;
  }

  $effect(() => {
    motion.reduced = still || realReduced;
  });

  onMount(() => {
    const timer = setInterval(refreshReadout, 1000);
    return () => {
      clearInterval(timer);
      motion.reduced = realReduced;
    };
  });
</script>

<div
  class="flex h-screen flex-col overflow-hidden bg-zinc-950 md:flex-row"
  data-lift-phase={lift.phase}
>
  <aside
    class={[
      "flex max-h-[38vh] shrink-0 flex-col gap-4 overflow-y-auto border-b border-white/5 bg-zinc-950 px-4 pt-[max(1rem,var(--native-safe-area-top,0px))] pb-4 text-sm text-white/80 transition-opacity duration-150 motion-reduce:transition-none md:max-h-none md:w-80 md:border-r md:border-b-0",
      lift.phase === "leaving" && "opacity-0",
    ]}
  >
    <header>
      <h1 class="font-serif text-xl text-white">Field</h1>
      <p class="mt-1 text-white/55">
        {libraryRows.length} memories in the library, up to 28 in the field.
      </p>
    </header>

    <div role="group" aria-labelledby="composition-label">
      <h2 id="composition-label" class="mb-2 text-white/55">Composition</h2>
      <div class="grid grid-cols-2 gap-2">
        {#each COMPOSITIONS as name (name)}
          <button
            type="button"
            onclick={() => (composition = name)}
            aria-pressed={composition === name}
            class={[
              "rounded-lg px-1 py-2 text-sm font-medium transition-colors focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-(--nk-cyan)",
              composition === name
                ? "bg-(--nk-cyan) text-zinc-950"
                : "bg-white/5 text-white/55 hover:bg-white/10 hover:text-white/80",
            ]}>{name}</button
          >
        {/each}
      </div>
    </div>

    <label class="flex items-center justify-between gap-3">
      <span>Bring three forward</span>
      <input
        type="checkbox"
        bind:checked={spotlight}
        class="size-4 accent-(--nk-cyan)"
      />
    </label>

    <label class="flex flex-col gap-2">
      <span>Dim {dim.toFixed(2)}</span>
      <input
        type="range"
        min="0"
        max="1"
        step="0.05"
        bind:value={dim}
        class="accent-(--nk-cyan)"
      />
    </label>

    <label class="flex items-center justify-between gap-3">
      <span>Type label overlay</span>
      <input
        type="checkbox"
        bind:checked={labels}
        class="size-4 accent-(--nk-cyan)"
      />
    </label>

    <label class="flex items-center justify-between gap-3">
      <span>Still (reduced motion)</span>
      <input
        type="checkbox"
        bind:checked={still}
        class="size-4 accent-(--nk-cyan)"
      />
    </label>

    <p class="text-white/55 tabular-nums" data-readout>{readout}</p>

    <footer class="mt-auto flex flex-col gap-2">
      <a
        href={libraryHref}
        class="rounded-lg bg-white/5 px-3 py-2 text-center font-medium text-white/80 hover:bg-white/10 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-(--nk-cyan)"
        >Back to the library</a
      >
      <button
        type="button"
        onclick={cancelLift}
        class="rounded-lg px-3 py-2 text-white/55 hover:text-white/80 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-(--nk-cyan)"
        >Cancel lift</button
      >
    </footer>
  </aside>

  <div class="relative min-h-0 min-w-0 flex-1">
    <Field memories={libraryRows} {composition} {focus} {dim} frame={onFrame}>
      {#snippet overlay(item)}
        {#if labels}
          <span
            class="absolute top-1 left-1 rounded bg-black/70 px-1.5 py-0.5 text-[0.6875rem] text-white/80"
            >{item.memory.type}</span
          >
        {/if}
      {/snippet}
    </Field>
  </div>
</div>
