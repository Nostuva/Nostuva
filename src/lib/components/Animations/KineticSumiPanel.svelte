<script lang="ts">
  import type {
    KineticSumiColorParam,
    KineticSumiController,
    KineticSumiNumericParam,
  } from "./kineticSumiState.svelte";

  interface Props {
    controller: KineticSumiController;
  }

  interface SliderControl {
    key: KineticSumiNumericParam;
    label: string;
    note?: string;
    min: number;
    max: number;
    step: number;
    precision?: number;
  }

  interface ColorControl {
    key: KineticSumiColorParam;
    label: string;
  }

  let { controller }: Props = $props();

  const sliders: SliderControl[] = [
    {
      key: "filamentRate",
      label: "Filament rate",
      note: "lines/sec",
      min: 0.1,
      max: 6,
      step: 0.1,
      precision: 1,
    },
    {
      key: "travelSpeed",
      label: "Travel speed",
      min: 1,
      max: 12,
      step: 0.2,
      precision: 1,
    },
    {
      key: "wander",
      label: "Wander",
      min: 0.005,
      max: 0.12,
      step: 0.002,
      precision: 3,
    },
    {
      key: "lineLifetime",
      label: "Line lifetime",
      note: "frames",
      min: 120,
      max: 1100,
      step: 20,
    },
    {
      key: "branchChance",
      label: "Branch chance",
      min: 0,
      max: 0.08,
      step: 0.002,
      precision: 3,
    },
    {
      key: "nodeChance",
      label: "Ink node chance",
      min: 0,
      max: 0.035,
      step: 0.001,
      precision: 3,
    },
    {
      key: "splatterDensity",
      label: "Splatter density",
      min: 0,
      max: 0.45,
      step: 0.01,
      precision: 2,
    },
    {
      key: "inkWeight",
      label: "Ink weight",
      min: 0.35,
      max: 2.8,
      step: 0.05,
      precision: 2,
    },
    {
      key: "vignetteStrength",
      label: "Vignette",
      min: 0,
      max: 1.6,
      step: 0.02,
      precision: 2,
    },
    {
      key: "lightPoolStrength",
      label: "Light pools",
      min: 0.1,
      max: 1.2,
      step: 0.02,
      precision: 2,
    },
  ];

  const colors: ColorControl[] = [
    { key: "colorHighlight", label: "Highlight" },
    { key: "colorShadow", label: "Shadow" },
    { key: "colorInk", label: "Ink" },
  ];

  function formatValue(value: number, precision = 0) {
    if (precision === 0) return String(value);
    return value.toFixed(precision).replace(/0+$/, "").replace(/\.$/, "");
  }
</script>

<div class="flex h-full flex-col overflow-hidden">
  <div class="border-b border-white/6 px-5 pt-5 pb-4">
    <p
      class="text-[11px] font-medium tracking-[0.22em] text-white/50 uppercase"
    >
      Kinetic Sumi
    </p>
    <h2 class="mt-2 text-lg font-medium text-white/90">Ink in flight</h2>
    <p class="mt-2 text-sm leading-relaxed text-white/55">
      Edge-born filaments crossing a smoked paper field, pooling and splitting
      before they disappear.
    </p>
  </div>

  <div class="flex-1 space-y-7 overflow-y-auto px-5 py-5">
    <section class="space-y-3">
      <div class="flex items-center justify-between gap-3">
        <h3
          class="text-xs font-semibold tracking-[0.18em] text-white/50 uppercase"
        >
          Seed
        </h3>
        <span
          class="rounded-full bg-white/5 px-2 py-0.5 text-[10px] text-white/50"
        >
          deterministic
        </span>
      </div>

      <input
        type="number"
        min="1"
        bind:value={controller.params.seed}
        onchange={() => controller.setSeed(controller.params.seed)}
        class="w-full rounded-xl border border-white/8 bg-black/18 px-3 py-2.5 text-center font-mono text-sm text-white/90 transition outline-none focus:border-white/25 focus:bg-black/26"
      />

      <div class="grid grid-cols-2 gap-2">
        <button
          type="button"
          class="panel-action"
          onclick={() => controller.previousSeed()}
        >
          Prev
        </button>
        <button
          type="button"
          class="panel-action"
          onclick={() => controller.nextSeed()}
        >
          Next
        </button>
      </div>

      <button
        type="button"
        class="panel-action w-full"
        onclick={() => controller.randomSeed()}
      >
        Random seed
      </button>
    </section>

    <section class="space-y-4">
      <h3
        class="text-xs font-semibold tracking-[0.18em] text-white/50 uppercase"
      >
        Parameters
      </h3>

      {#each sliders as slider (slider.key)}
        <label class="block">
          <span class="mb-2 flex items-center justify-between gap-3">
            <span class="text-sm text-white/82">
              {slider.label}
              {#if slider.note}
                <span class="text-xs text-white/55">({slider.note})</span>
              {/if}
            </span>
            <span class="font-mono text-xs text-white/70 tabular-nums">
              {formatValue(controller.params[slider.key], slider.precision)}
            </span>
          </span>
          <input
            type="range"
            min={slider.min}
            max={slider.max}
            step={slider.step}
            bind:value={controller.params[slider.key]}
            class="sumi-range"
          />
        </label>
      {/each}
    </section>

    <section class="space-y-3">
      <h3
        class="text-xs font-semibold tracking-[0.18em] text-white/50 uppercase"
      >
        Colors
      </h3>

      {#each colors as color (color.key)}
        <label
          class="flex items-center justify-between gap-3 rounded-xl border border-white/6 bg-white/2.5 px-3 py-2.5"
        >
          <span class="text-sm text-white/78">{color.label}</span>
          <span class="flex items-center gap-2">
            <input
              type="color"
              bind:value={controller.params[color.key]}
              class="size-8 rounded-md border-0 bg-transparent p-0"
              aria-label={`${color.label} color`}
            />
            <span class="w-16 font-mono text-xs text-white/70">
              {controller.params[color.key]}
            </span>
          </span>
        </label>
      {/each}
    </section>

    <section class="space-y-3 pb-2">
      <h3
        class="text-xs font-semibold tracking-[0.18em] text-white/50 uppercase"
      >
        Actions
      </h3>

      <div class="grid grid-cols-2 gap-2">
        <button
          type="button"
          class="panel-action"
          onclick={() => controller.togglePause()}
        >
          {controller.paused ? "Play" : "Pause"}
        </button>
        <button
          type="button"
          class="panel-action"
          onclick={() => controller.clear()}
        >
          Clear
        </button>
      </div>

      <button
        type="button"
        class="panel-action panel-action-primary w-full"
        onclick={() => controller.reset()}
      >
        Reset all
      </button>
    </section>
  </div>
</div>

<style>
  .panel-action {
    border-radius: 0.9rem;
    border: 1px solid rgba(255, 255, 255, 0.075);
    background: rgba(255, 255, 255, 0.045);
    padding: 0.65rem 0.8rem;
    color: rgba(245, 242, 235, 0.76);
    font-size: 0.82rem;
    transition:
      background 180ms ease,
      border-color 180ms ease,
      color 180ms ease,
      transform 180ms ease;
  }

  .panel-action:hover {
    border-color: rgba(231, 226, 214, 0.22);
    background: rgba(255, 255, 255, 0.075);
    color: rgba(255, 252, 244, 0.94);
    transform: translateY(-1px);
  }

  .panel-action-primary {
    background: rgba(214, 176, 118, 0.13);
    color: rgba(248, 226, 190, 0.86);
  }

  .sumi-range {
    width: 100%;
    accent-color: #c9a66f;
  }
</style>
