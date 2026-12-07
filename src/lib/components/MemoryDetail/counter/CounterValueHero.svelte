<script lang="ts">
  import type { Snippet } from "svelte";

  interface Props {
    value: number;
    label: string;
    title?: string | null;
    subtitle?: string | null;
    textColor?: string;
    glowColor?: string;
    flare?: boolean;
    onactivate?: () => void;
    activateLabel?: string;
    tube?: boolean;
    titleField?: Snippet;
  }

  let {
    value,
    label,
    title,
    subtitle,
    textColor = "#F5C842",
    glowColor = "#f0a64e",
    flare = false,
    onactivate,
    activateLabel,
    tube = false,
    titleField,
  }: Props = $props();
</script>

<div
  class={[
    "counter-hero relative flex flex-col items-center px-6 text-center",
    tube ? "pt-6 pb-3" : "pt-10 pb-6",
  ]}
  style="--glow: {glowColor}; --text: {textColor};"
>
  <p
    class={[
      "relative text-[11px] font-medium uppercase",
      tube ? "tube-label" : "tracking-[0.3em]",
    ]}
    style={tube ? undefined : `color: ${textColor};`}
    data-pond-keepout="text"
  >
    {label}
  </p>
  <div class="relative">
    <div class="halo pointer-events-none" aria-hidden="true"></div>
    {#if onactivate}
      <button
        type="button"
        class={["hero-button neon-value relative tabular-nums", tube && "tube"]}
        data-pond-keepout="column:6.5"
        style={tube ? undefined : `color: ${textColor};`}
        aria-label={activateLabel}
        onclick={onactivate}
      >
        {value}
      </button>
      <p class="sr-only" aria-live="polite">{label}: {value}</p>
    {:else}
      <p
        class={["neon-value relative tabular-nums", tube && "tube"]}
        data-pond-keepout="column:6.5"
        style={tube ? undefined : `color: ${textColor};`}
        aria-live="polite"
      >
        <span class="sr-only">{label}: </span>{value}
      </p>
    {/if}
    {#if flare}
      <div class="flare pointer-events-none" aria-hidden="true">
        <div class="flare-bloom"></div>
        <div class="flare-line"></div>
        <div class="flare-core"></div>
      </div>
    {/if}
  </div>
  {#if titleField}
    <h1 class="relative mt-4 w-full max-w-md text-xl font-medium text-white/90">
      {@render titleField()}
    </h1>
  {:else if title}
    <h1
      class="relative mt-4 max-w-md text-xl font-medium text-white/90"
      data-copy="title"
    >
      {title}
    </h1>
  {/if}
  {#if subtitle}
    <p class="relative mt-1 text-sm text-white/62">{subtitle}</p>
  {/if}
</div>

<style>
  .counter-hero {
    overflow-x: clip;
  }

  .neon-value {
    font-family: var(--font-serif);
    font-weight: 300;
    font-size: clamp(6rem, 26vw, 9.5rem);
    line-height: 0.95;
    letter-spacing: 0.01em;
    text-shadow:
      0 0 5px color-mix(in srgb, var(--glow) 75%, transparent),
      0 0 16px color-mix(in srgb, var(--glow) 55%, transparent),
      0 0 50px color-mix(in srgb, var(--glow) 35%, transparent),
      0 0 130px color-mix(in srgb, var(--glow) 22%, transparent);
    animation: neon-pulse 3.4s ease-in-out infinite;
  }

  .hero-button {
    display: block;
    margin: 0 auto;
    padding: 0;
    background: none;
    border: 0;
    cursor: pointer;
    -webkit-tap-highlight-color: transparent;
  }

  .hero-button:focus-visible {
    outline: 1px solid color-mix(in srgb, var(--text) 45%, transparent);
    outline-offset: 0.25rem;
    border-radius: 0.5rem;
  }

  .tube-label {
    letter-spacing: 0.42em;
    padding-left: 0.42em;
    font-size: 0.8rem;
    font-weight: 400;
    color: rgba(255, 255, 255, 0.86);
  }

  .neon-value.tube {
    font-size: clamp(5.5rem, min(26vw, 15.5dvh), 9.5rem);
    color: color-mix(in srgb, var(--text) 22%, #fff6e4);
    text-shadow:
      0 0 3px rgba(255, 246, 228, 0.85),
      0 0 9px color-mix(in srgb, var(--glow) 90%, transparent),
      0 0 26px color-mix(in srgb, var(--glow) 65%, transparent),
      0 0 70px color-mix(in srgb, var(--glow) 40%, transparent),
      0 0 150px color-mix(in srgb, var(--glow) 24%, transparent);
  }

  .halo {
    position: absolute;
    inset: -40% -60%;
    background: radial-gradient(
      ellipse 60% 55% at 50% 50%,
      color-mix(in srgb, var(--glow) 14%, transparent) 0%,
      transparent 70%
    );
    animation: halo-pulse 3.4s ease-in-out infinite;
  }

  @keyframes neon-pulse {
    0%,
    100% {
      opacity: 0.92;
    }
    50% {
      opacity: 1;
    }
  }

  @keyframes halo-pulse {
    0%,
    100% {
      opacity: 0.85;
    }
    50% {
      opacity: 1.1;
    }
  }

  .flare {
    position: absolute;
    left: 50%;
    bottom: -0.4rem;
    width: min(24rem, 82vw);
    transform: translateX(-50%);
  }

  .flare-line {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 1.5px;
    background: linear-gradient(
      90deg,
      transparent 0%,
      color-mix(in srgb, var(--glow) 60%, transparent) 25%,
      #fff7e8 50%,
      color-mix(in srgb, var(--glow) 60%, transparent) 75%,
      transparent 100%
    );
  }

  .flare-bloom {
    position: absolute;
    left: 50%;
    bottom: -2.5rem;
    width: 18rem;
    height: 5rem;
    transform: translateX(-50%);
    background: radial-gradient(
      ellipse 50% 50% at 50% 50%,
      color-mix(in srgb, var(--glow) 38%, transparent) 0%,
      color-mix(in srgb, var(--glow) 12%, transparent) 45%,
      transparent 75%
    );
    filter: blur(10px);
    animation: halo-pulse 3.4s ease-in-out infinite;
  }

  .flare-core {
    position: absolute;
    left: 50%;
    bottom: -0.55rem;
    width: 3.5rem;
    height: 1.25rem;
    transform: translateX(-50%);
    border-radius: 50%;
    background: radial-gradient(
      ellipse at center,
      #fffdf5 0%,
      color-mix(in srgb, var(--glow) 80%, transparent) 40%,
      transparent 75%
    );
    filter: blur(1px);
  }

  @media (prefers-reduced-motion: reduce) {
    .neon-value,
    .halo,
    .flare-bloom {
      animation: none;
    }
  }
</style>
