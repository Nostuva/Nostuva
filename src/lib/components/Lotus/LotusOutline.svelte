<script lang="ts">
  import {
    LOTUS_MIRROR,
    LOTUS_PATH,
    LOTUS_STROKES,
    LOTUS_VIEWBOX,
  } from "./lotusArt";

  let {
    size = 24,
    draw = 1,
    trace = false,
    class: className = "",
  }: {
    size?: number;
    draw?: number;
    trace?: boolean;
    class?: string;
  } = $props();

  const id = $props.id();
  const lit = $derived(trace || draw < 1);
</script>

<svg
  width={size}
  height={size}
  viewBox={LOTUS_VIEWBOX}
  class={["lotus-outline", className]}
  data-lit={lit}
  data-trace={trace}
  style:--draw={draw}
  aria-hidden="true"
>
  <mask
    id="{id}-mask"
    maskUnits="userSpaceOnUse"
    x="284"
    y="274"
    width="1481"
    height="1481"
  >
    <g
      class="strokes"
      fill="none"
      stroke="#fff"
      stroke-linecap="round"
      stroke-linejoin="round"
    >
      {#each LOTUS_STROKES as stroke, index (stroke.d)}
        <path
          d={stroke.d}
          pathLength="1"
          style:--from={stroke.from}
          style:--to={stroke.to}
          style:--i={index}
        />
        <path
          d={stroke.d}
          pathLength="1"
          transform={LOTUS_MIRROR}
          style:--from={stroke.from}
          style:--to={stroke.to}
          style:--i={index}
        />
      {/each}
    </g>
  </mask>
  <path class="base" d={LOTUS_PATH} />
  <path class="light" d={LOTUS_PATH} mask="url(#{id}-mask)" />
</svg>

<style>
  .lotus-outline {
    flex: none;
    overflow: visible;
  }

  .base {
    fill: currentColor;
    stroke: currentColor;
    stroke-width: var(--lotus-weight, 0px);
    opacity: 1;
    transition: opacity 360ms ease;
  }

  .light {
    fill: var(--lotus-light, currentColor);
    opacity: 0;
    transition: opacity 360ms ease;
  }

  [data-lit="true"] .base {
    opacity: var(--lotus-dim, 0.3);
  }

  [data-lit="true"] .light {
    opacity: 1;
  }

  .strokes {
    stroke-width: 76px;
  }

  .strokes path {
    stroke-dasharray: 1 2;
    stroke-dashoffset: calc(
      1px *
        (
          1 -
            clamp(0, (var(--draw) - var(--from)) / (var(--to) - var(--from)), 1)
        )
    );
  }

  [data-trace="true"] .strokes path {
    stroke-dasharray: 0.34 0.66;
    stroke-dashoffset: 0;
    animation: chase 2.6s linear infinite;
    animation-delay: calc(var(--i) * -0.55s);
  }

  @keyframes chase {
    to {
      stroke-dashoffset: -1;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    [data-trace="true"] .strokes path {
      animation: none;
    }

    [data-trace="true"] .light {
      opacity: 0;
    }

    [data-trace="true"] .base {
      opacity: 1;
    }

    .base,
    .light {
      transition-duration: 1ms;
    }
  }
</style>
