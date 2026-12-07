<script lang="ts">
  import { onMount } from "svelte";
  import { page } from "$app/state";
  import { motion } from "$lib/motion/prefs.svelte";
  import { LOTUS_PATHS, LOTUS_VIEWBOX } from "./lotusPaths";
  import { shouldPlayOpening } from "./launch";
  import { opening } from "./state.svelte";

  type Phase = "pending" | "playing" | "leaving" | "done";

  const PLAY_MS = 1900;
  const STILL_MS = 900;
  const LEAVE_MS = 560;
  const STILL_LEAVE_MS = 200;
  const LEAVE_EASE = "cubic-bezier(0.65, 0, 0.35, 1)";
  const MODIFIER_KEYS = new Set([
    "Shift",
    "Control",
    "Alt",
    "Meta",
    "CapsLock",
  ]);
  const OUTER = { delay: 140, duration: 1150 };
  const INNER_FIRST = 380;
  const INNER_STEP = 80;
  const INNER_DURATION = 800;

  let phase = $state<Phase>("pending");
  let skipped = $state(false);
  let skippedByKey = $state(false);
  let cover: HTMLDivElement | undefined = $state();
  let lotus: HTMLDivElement | undefined = $state();

  const timings = LOTUS_PATHS.map((_, index) =>
    index === 0
      ? OUTER
      : {
          delay: INNER_FIRST + (index - 1) * INNER_STEP,
          duration: INNER_DURATION,
        },
  );

  function visibleAnchor(): HTMLElement | null {
    const anchors = document.querySelectorAll<HTMLElement>(
      '[data-panel-anchor="lotus"]',
    );
    for (const anchor of anchors) {
      const box = anchor.getBoundingClientRect();
      if (box.width > 0 && box.height > 0) return anchor;
    }
    return null;
  }

  function handOver(reduced: boolean) {
    if (!cover || !lotus) return;
    const duration = reduced ? STILL_LEAVE_MS : LEAVE_MS;
    const options = { duration, easing: LEAVE_EASE, fill: "forwards" } as const;
    cover.animate([{ opacity: 1 }, { opacity: 0 }], options);
    const anchor = reduced ? null : visibleAnchor();
    if (!anchor) {
      lotus.animate(
        [
          { opacity: 1, transform: "none" },
          { opacity: 0, transform: reduced ? "none" : "scale(1.06)" },
        ],
        options,
      );
      return;
    }
    const from = lotus.getBoundingClientRect();
    const to = anchor.getBoundingClientRect();
    const scale = Math.min(to.width / from.width, to.height / from.height);
    const dx = to.left + to.width / 2 - (from.left + from.width / 2);
    const dy = to.top + to.height / 2 - (from.top + from.height / 2);
    lotus.animate(
      [
        { opacity: 1, transform: "none" },
        {
          opacity: 1,
          transform: `translate(${dx}px, ${dy}px) scale(${scale})`,
          offset: 0.7,
        },
        {
          opacity: 0,
          transform: `translate(${dx}px, ${dy}px) scale(${scale})`,
        },
      ],
      options,
    );
  }

  onMount(() => {
    let cancelled = false;
    let playTimer: ReturnType<typeof setTimeout> | undefined;
    let doneTimer: ReturnType<typeof setTimeout> | undefined;

    function leave(early: boolean) {
      if (phase !== "playing") return;
      const reduced = motion.reduced;
      if (early) skipped = true;
      clearTimeout(playTimer);
      phase = "leaving";
      opening.active = false;
      handOver(reduced);
      doneTimer = setTimeout(
        () => (phase = "done"),
        (reduced ? STILL_LEAVE_MS : LEAVE_MS) + 40,
      );
    }

    function interrupt(event: Event) {
      if (phase === "pending" || phase === "done" || skippedByKey) return;
      event.preventDefault();
      event.stopImmediatePropagation();
      leave(true);
    }

    function skipOnKey(event: KeyboardEvent) {
      if (event.repeat || MODIFIER_KEYS.has(event.key)) return;
      if (phase === "playing") skippedByKey = true;
      leave(true);
    }

    window.addEventListener("keydown", skipOnKey, true);
    window.addEventListener("pointerdown", interrupt, true);
    window.addEventListener("click", interrupt, true);

    void shouldPlayOpening(page.url).then(play => {
      if (cancelled) return;
      if (!play) {
        opening.active = false;
        phase = "done";
        return;
      }
      phase = "playing";
      playTimer = setTimeout(
        () => leave(false),
        motion.reduced ? STILL_MS : PLAY_MS,
      );
    });

    return () => {
      cancelled = true;
      clearTimeout(playTimer);
      clearTimeout(doneTimer);
      opening.active = false;
      window.removeEventListener("keydown", skipOnKey, true);
      window.removeEventListener("pointerdown", interrupt, true);
      window.removeEventListener("click", interrupt, true);
    };
  });
</script>

{#if phase !== "done"}
  <div
    class="opening"
    class:skipped
    class:passthrough={skippedByKey}
    aria-hidden="true"
    data-opening={phase}
  >
    <div class="cover" bind:this={cover}></div>
    {#if phase !== "pending"}
      <div class="lotus" bind:this={lotus}>
        <svg viewBox={LOTUS_VIEWBOX} class="halo" focusable="false">
          {#each LOTUS_PATHS as path, index (index)}
            <path
              d={path}
              pathLength="1"
              class="trace"
              style:--delay="{timings[index].delay}ms"
              style:--duration="{timings[index].duration}ms"
            />
          {/each}
          <path d={LOTUS_PATHS.join(" ")} class="fill" />
        </svg>
        <svg viewBox={LOTUS_VIEWBOX} class="drawing" focusable="false">
          {#each LOTUS_PATHS as path, index (index)}
            <path
              d={path}
              pathLength="1"
              class="trace"
              style:--delay="{timings[index].delay}ms"
              style:--duration="{timings[index].duration}ms"
            />
            <path
              d={path}
              pathLength="1"
              class="pen"
              style:--delay="{timings[index].delay}ms"
              style:--duration="{timings[index].duration}ms"
            />
          {/each}
          <path d={LOTUS_PATHS.join(" ")} class="fill" />
        </svg>
      </div>
    {/if}
  </div>
{/if}

<style>
  .opening {
    --light: 196 222 240;
    position: fixed;
    inset: 0;
    z-index: 200;
    display: grid;
    place-items: center;
    cursor: default;
  }

  .opening.passthrough {
    pointer-events: none;
  }

  .cover {
    position: absolute;
    inset: 0;
    background: #07090d;
  }

  .lotus {
    position: relative;
    width: clamp(150px, 26vmin, 340px);
    aspect-ratio: 1;
  }

  .lotus svg {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    overflow: visible;
  }

  .halo {
    filter: blur(12px);
    opacity: 0.7;
  }

  .trace,
  .pen {
    fill: none;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .trace {
    stroke: rgb(var(--light));
    stroke-width: 7;
    stroke-dasharray: 1;
    stroke-dashoffset: 1;
    animation:
      draw var(--duration) var(--delay) cubic-bezier(0.5, 0.05, 0.25, 1)
        forwards,
      settle 520ms 1480ms ease-in forwards;
  }

  .pen {
    stroke: rgb(236 246 252);
    stroke-width: 11;
    stroke-dasharray: 0.035 1.2;
    stroke-dashoffset: 0.035;
    opacity: 0;
    animation: pen var(--duration) var(--delay) cubic-bezier(0.5, 0.05, 0.25, 1)
      forwards;
  }

  .fill {
    fill: rgb(255 255 255 / 0.9);
    fill-opacity: 0;
    stroke: none;
    animation: bloom 650ms 1150ms cubic-bezier(0.16, 1, 0.3, 1) forwards;
  }

  .halo .fill {
    fill: rgb(var(--light));
    animation-name: bloom-halo;
  }

  .skipped .trace,
  .skipped .pen,
  .skipped .fill {
    animation: none;
  }

  .skipped .trace {
    stroke-dashoffset: 0;
    stroke-opacity: 0;
  }

  .skipped .pen {
    opacity: 0;
  }

  .skipped .fill {
    fill-opacity: 0.9;
  }

  .skipped .halo .fill {
    fill-opacity: 0.35;
  }

  @keyframes draw {
    from {
      stroke-dashoffset: 1;
    }
    to {
      stroke-dashoffset: 0;
    }
  }

  @keyframes pen {
    from {
      stroke-dashoffset: 0.035;
      opacity: 1;
    }
    88% {
      opacity: 1;
    }
    to {
      stroke-dashoffset: -0.965;
      opacity: 0;
    }
  }

  @keyframes settle {
    to {
      stroke-opacity: 0;
    }
  }

  @keyframes bloom {
    to {
      fill-opacity: 0.9;
    }
  }

  @keyframes bloom-halo {
    to {
      fill-opacity: 0.35;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .trace,
    .pen,
    .fill {
      animation: none;
    }

    .trace {
      stroke-dashoffset: 0;
      stroke-opacity: 0;
    }

    .pen {
      opacity: 0;
    }

    .fill {
      fill-opacity: 0.9;
    }

    .halo .fill {
      fill-opacity: 0.35;
    }
  }
</style>
