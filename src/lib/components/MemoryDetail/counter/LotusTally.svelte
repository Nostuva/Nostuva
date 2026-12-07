<script lang="ts">
  import { scale } from "svelte/transition";
  import { cubicOut } from "svelte/easing";
  import {
    DENSE_ROW_SLOTS,
    LOTUS_ROWS,
    LOTUS_ROW_SLOTS,
    tallyLabel,
    tallyLayout,
    type TallyIcon,
  } from "$lib/utils/counterDays";
  import {
    CRIMSON_PALETTE,
    EMBER_PALETTE,
    tierPaletteCss,
  } from "$animations/lotusTiers";

  interface Props {
    count: number;
    textColor: string;
    glowColor: string;
    size?: "md" | "sm";
    align?: "center" | "start";
    when?: string;
    reserve?: boolean;
  }

  interface TallyItem {
    key: string;
    icon: TallyIcon | "more";
  }

  const PETALS = [
    "M12 3.6c2.7 2.7 2.7 7.2 0 11.8-2.7-4.6-2.7-9.1 0-11.8Z",
    "M6.6 6.6c-.9 3.7.8 6.9 5.4 8.8-.5-3.7-2.2-6.5-5.4-8.8Z",
    "M17.4 6.6c.9 3.7-.8 6.9-5.4 8.8.5-3.7 2.2-6.5 5.4-8.8Z",
    "M2.6 10.2c.4 4.3 3.7 7.4 9.4 7.7-2.3-2.6-5.1-5.5-9.4-7.7Z",
    "M21.4 10.2c-.4 4.3-3.7 7.4-9.4 7.7 2.3-2.6 5.1-5.5 9.4-7.7Z",
  ];
  const CORE_PETALS = PETALS.slice(0, 3);
  const WATER_LINE = "M6 20.2c3.7 1.1 8.3 1.1 12 0";
  const INNER_RING = "translate(12 15.4) scale(0.6) translate(-12 -15.4)";
  const CORE_RING = "translate(12 15.4) scale(0.34) translate(-12 -15.4)";
  const MERGE_MS = 300;
  const TIER_STYLE: Partial<Record<TallyIcon, string>> = {
    ember: tierPaletteCss(EMBER_PALETTE),
    crimson: tierPaletteCss(CRIMSON_PALETTE),
  };

  let {
    count,
    textColor,
    glowColor,
    size = "md",
    align = "center",
    when = "today",
    reserve = false,
  }: Props = $props();

  let reducedMotion = $state(false);

  $effect(() => {
    const query = window.matchMedia("(prefers-reduced-motion: reduce)");
    reducedMotion = query.matches;
    const listener = () => (reducedMotion = query.matches);
    query.addEventListener("change", listener);
    return () => query.removeEventListener("change", listener);
  });

  function leave(_node: Element) {
    return {
      duration: reducedMotion ? 0 : MERGE_MS * 0.7,
      css: (t: number) =>
        `position: absolute; opacity: ${t}; transform: scale(${0.55 + 0.45 * t});`,
    };
  }

  const layout = $derived(tallyLayout(count));
  const dense = $derived(
    layout.icons.length + (layout.hiddenTaps > 0 ? 1 : 0) >
      LOTUS_ROW_SLOTS * LOTUS_ROWS,
  );
  const rows = $derived.by(() => {
    const seen: Partial<Record<string, number>> = {};
    const items: TallyItem[] = layout.icons.map(icon => {
      const ordinal = seen[icon] ?? 0;
      seen[icon] = ordinal + 1;
      return { key: `${icon}-${ordinal}`, icon };
    });
    if (layout.hiddenTaps > 0) items.push({ key: "more", icon: "more" });
    const perRow = dense ? DENSE_ROW_SLOTS : LOTUS_ROW_SLOTS;
    const result: TallyItem[][] = [];
    for (let i = 0; i < items.length; i += perRow) {
      result.push(items.slice(i, i + perRow));
    }
    return result;
  });
</script>

{#if count > 0}
  <div
    class="lotus-tally {size}"
    class:reserve
    class:dense
    class:start={align === "start"}
    style="--text: {textColor}; --glow: {glowColor};"
    role="img"
    aria-label={tallyLabel(count, when)}
  >
    {#each rows as row, rowIndex (rowIndex)}
      <div class="row">
        {#each row as item (item.key)}
          <span
            class="slot {item.icon}"
            style={TIER_STYLE[item.icon as TallyIcon]}
            in:scale={{
              duration: reducedMotion ? 0 : MERGE_MS,
              start: 0.3,
              easing: cubicOut,
            }}
            out:leave
          >
            {#if item.icon === "dot"}
              <span class="dot"></span>
            {:else if item.icon === "more"}
              <span class="more tabular-nums">+{layout.hiddenTaps}</span>
            {:else}
              <svg
                class="lotus"
                viewBox="0 0 24 24"
                fill="none"
                stroke="currentColor"
                stroke-width="1.15"
                stroke-linecap="round"
                stroke-linejoin="round"
                aria-hidden="true"
              >
                {#each PETALS as petal (petal)}
                  <path d={petal} />
                {/each}
                {#if item.icon === "ember" || item.icon === "crimson"}
                  <g transform={INNER_RING}>
                    {#each PETALS as petal (petal)}
                      <path d={petal} vector-effect="non-scaling-stroke" />
                    {/each}
                  </g>
                {/if}
                {#if item.icon === "crimson"}
                  <g transform={CORE_RING}>
                    {#each CORE_PETALS as petal (petal)}
                      <path d={petal} vector-effect="non-scaling-stroke" />
                    {/each}
                  </g>
                {/if}
                <path d={WATER_LINE} />
              </svg>
            {/if}
          </span>
        {/each}
      </div>
    {/each}
  </div>
{:else if reserve}
  <div class="lotus-tally {size} reserve" aria-hidden="true"></div>
{/if}

<style>
  .lotus-tally {
    --lotus-full: var(--tally-size, 2.7rem);
    --lotus: var(--lotus-full);
    --dot: 0.62rem;
    --gap: 0.55rem;
    --row-gap: 0.35rem;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--row-gap);
  }

  .lotus-tally.reserve {
    min-height: calc(var(--lotus-full) * 2 + var(--row-gap));
  }

  .lotus-tally.sm {
    --lotus-full: 1.9rem;
    --lotus: var(--lotus-full);
    --dot: 0.55rem;
    --gap: 0.4rem;
  }

  .lotus-tally.dense {
    --lotus: min(1.95rem, calc((100cqw - 1rem) / 12.6), var(--lotus-full));
    --dot: calc(var(--lotus) * 0.26);
    --gap: calc(var(--lotus) * 0.13);
  }

  .lotus-tally.sm.dense {
    --lotus: 1.55rem;
    --dot: 0.45rem;
    --gap: 0.25rem;
  }

  .lotus-tally.dense .slot.ember .lotus {
    transform: scale(1.06);
  }

  .lotus-tally.dense .slot.crimson .lotus {
    transform: scale(1.12);
  }

  .lotus-tally.start {
    align-items: flex-start;
  }

  .row {
    display: flex;
    align-items: center;
    gap: var(--gap);
    min-height: var(--lotus);
  }

  .slot {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .lotus {
    overflow: visible;
    width: var(--lotus);
    height: var(--lotus);
    color: color-mix(in srgb, var(--glow) 55%, #ffe2ae);
    filter: drop-shadow(
        0 0 3px color-mix(in srgb, var(--glow) 85%, transparent)
      )
      drop-shadow(0 0 11px color-mix(in srgb, var(--glow) 45%, transparent));
  }

  .slot.ember .lotus,
  .slot.crimson .lotus {
    position: relative;
    color: var(--tier-stroke);
    transform-origin: 50% 70%;
    filter: drop-shadow(
        0 0 3px color-mix(in srgb, var(--tier-halo) 90%, transparent)
      )
      drop-shadow(
        0 0 13px color-mix(in srgb, var(--tier-halo) 65%, transparent)
      );
  }

  .slot.ember .lotus {
    transform: scale(1.1);
  }

  .slot.crimson .lotus {
    transform: scale(1.2);
    stroke-width: 1.3;
  }

  .slot.crimson::before {
    content: "";
    position: absolute;
    inset: 14% 8% 22%;
    border-radius: 50%;
    background: radial-gradient(
      circle,
      color-mix(in srgb, var(--tier-core) 75%, transparent) 0%,
      color-mix(in srgb, var(--tier-halo) 30%, transparent) 45%,
      transparent 72%
    );
    opacity: 0.55;
    animation: crimson-breath 5200ms ease-in-out infinite;
  }

  @keyframes crimson-breath {
    0%,
    100% {
      opacity: 0.25;
    }
    50% {
      opacity: 0.85;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .slot.crimson::before {
      animation: none;
    }
  }

  .dot {
    width: var(--dot);
    height: var(--dot);
    margin: 0 calc(var(--lotus) * 0.14);
    border-radius: 50%;
    background: radial-gradient(
      circle at 50% 45%,
      #fff3d6 0%,
      color-mix(in srgb, var(--glow) 70%, #fff3d6) 55%,
      var(--glow) 100%
    );
    box-shadow:
      0 0 5px color-mix(in srgb, var(--glow) 95%, transparent),
      0 0 14px color-mix(in srgb, var(--glow) 55%, transparent);
  }

  .more {
    font-family: var(--font-serif);
    font-size: 1.05rem;
    color: var(--text);
    text-shadow: 0 0 10px color-mix(in srgb, var(--glow) 60%, transparent);
  }
</style>
