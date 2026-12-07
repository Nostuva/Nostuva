<script lang="ts">
  import type { SceneCatalogEntry, SceneSteer, SceneWatch } from "./host";
  import { sceneControls } from "./controlsState.svelte";

  interface Props {
    status: SceneWatch | null;
    catalog: SceneCatalogEntry[];
    steer: (steer: SceneSteer) => void;
  }

  let { status, catalog, steer }: Props = $props();

  const SPEEDS = [1, 4, 16];
  const RATES = [30, 24, 20, 15];
  const RATIOS = [2, 1.5, 1];
  const open = $derived(sceneControls.open);
  let scene = $state("");
  let variant = $state("");
  let stage = $state("");
  const chosen = $derived(catalog.find(entry => entry.id === scene));

  $effect(() => {
    steer({ watching: open });
  });

  $effect(() => {
    if (!open || !status || scene) return;
    scene = status.scene;
    variant = status.variant;
    stage = status.stage;
  });

  function pickScene(id: string) {
    scene = id;
    const entry = catalog.find(item => item.id === id);
    variant = entry?.variants[0] ?? "";
    stage = entry?.stages[0] ?? "";
  }

  function jump(opening: boolean) {
    steer({ jump: { scene, variant, stage, opening } });
  }

  function clock(seconds: number) {
    const whole = Math.max(0, Math.round(seconds));
    return `${Math.floor(whole / 60)}:${String(whole % 60).padStart(2, "0")}`;
  }

  const line = $derived.by(() => {
    if (!status) return "Starting…";
    if (status.changing)
      return `${status.changing.transition} → ${status.changing.target}, ${Math.round(status.changing.progress * 100)}%`;
    const where = [status.scene, status.variant, status.stage].join(" · ");
    return `${where} · ${status.next.transition} → ${status.next.scene} in ${clock(status.nextIn)}`;
  });

  function shortcut(event: KeyboardEvent) {
    if (
      event.code !== "KeyS" ||
      !event.altKey ||
      !(event.metaKey || event.ctrlKey)
    )
      return;
    event.preventDefault();
    sceneControls.open = !sceneControls.open;
  }
</script>

<svelte:window onkeydown={shortcut} />

<div class="scene-controls" data-backdrop-ignore data-inspect-ignore>
  {#if open}
    <div
      class="flex max-w-[min(44rem,calc(100vw-24px))] flex-col gap-2 rounded-[var(--nk-radius-card)] border border-[var(--nk-hairline)] bg-[var(--nk-surface-sheet)] p-3 text-[13px] text-white/80 shadow-[var(--nk-shadow-card)]"
      role="group"
      aria-label="Scene controls"
    >
      <div class="flex flex-wrap items-center gap-1.5">
        {#each SPEEDS as speed (speed)}
          <button
            type="button"
            class="pill"
            aria-pressed={status?.speed === speed}
            onclick={() => steer({ speed })}>{speed}×</button
          >
        {/each}
        <button
          type="button"
          class="pill"
          onclick={() => steer({ paused: !status?.paused })}
          >{status?.paused ? "Play" : "Pause"}</button
        >
        <button type="button" class="pill" onclick={() => steer({ next: true })}
          >Next change now</button
        >
      </div>
      <div class="flex flex-wrap items-center gap-1.5">
        <label class="field">
          <span>Scene</span>
          <select
            value={scene}
            onchange={event => pickScene(event.currentTarget.value)}
          >
            {#each catalog as entry (entry.id)}
              <option value={entry.id}>{entry.id}</option>
            {/each}
          </select>
        </label>
        <label class="field">
          <span>Variant</span>
          <select bind:value={variant}>
            {#each chosen?.variants ?? [] as item (item)}
              <option value={item}>{item}</option>
            {/each}
          </select>
        </label>
        <label class="field">
          <span>Drift</span>
          <select bind:value={stage}>
            {#each chosen?.stages ?? [] as item (item)}
              <option value={item}>{item}</option>
            {/each}
          </select>
        </label>
        <button type="button" class="pill" onclick={() => jump(false)}
          >Jump</button
        >
        <button type="button" class="pill" onclick={() => jump(true)}
          >Open from empty</button
        >
      </div>
      <div class="flex flex-wrap items-center gap-1.5">
        <label class="field">
          <span>Settled fps</span>
          <select
            value={status?.fps ?? 24}
            onchange={event =>
              steer({ fps: Number(event.currentTarget.value) })}
          >
            {#each RATES as rate (rate)}
              <option value={rate}>{rate}</option>
            {/each}
          </select>
        </label>
        <label class="field">
          <span>Changing fps</span>
          <select
            value={status?.busyFps ?? 30}
            onchange={event =>
              steer({ busyFps: Number(event.currentTarget.value) })}
          >
            {#each RATES as rate (rate)}
              <option value={rate}>{rate}</option>
            {/each}
          </select>
        </label>
        <label class="field">
          <span>Pixel ratio</span>
          <select
            value={status?.ratio ?? 2}
            onchange={event =>
              steer({ ratio: Number(event.currentTarget.value) })}
          >
            {#each RATIOS as ratio (ratio)}
              <option value={ratio}>{ratio}</option>
            {/each}
          </select>
        </label>
        <button
          type="button"
          class="pill ml-auto"
          onclick={() => (sceneControls.open = false)}>Hide</button
        >
      </div>
      <p class="text-white/60 tabular-nums" aria-live="polite">{line}</p>
    </div>
  {/if}
</div>

<style>
  .scene-controls {
    position: fixed;
    z-index: 60;
    left: 12px;
    bottom: calc(env(safe-area-inset-bottom, 0px) + 84px);
    display: flex;
    flex-direction: column;
    align-items: flex-start;
  }

  .pill {
    border: 1px solid var(--nk-hairline);
    border-radius: 999px;
    background: var(--nk-surface-raised);
    padding: 4px 11px;
    color: rgb(255 255 255 / 0.82);
    font-size: 13px;
    line-height: 1.3;
    min-height: 28px;
  }

  .pill:hover {
    background: var(--nk-surface-hover);
  }

  .pill[aria-pressed="true"] {
    border-color: var(--nk-hairline-match);
    color: var(--nk-cyan-soft);
  }

  .pill:focus-visible,
  .field select:focus-visible {
    outline: 2px solid var(--nk-cyan);
    outline-offset: 2px;
  }

  .field {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: rgb(255 255 255 / 0.55);
  }

  .field select {
    border: 1px solid var(--nk-hairline);
    border-radius: 999px;
    background: var(--nk-surface-raised);
    padding: 3px 8px;
    color: rgb(255 255 255 / 0.85);
    min-height: 28px;
  }
</style>
