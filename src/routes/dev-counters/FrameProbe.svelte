<script lang="ts">
  import { onMount } from "svelte";
  import { info } from "@tauri-apps/plugin-log";

  const QUIET_MS = 1500;

  let summary = $state("probe armed");

  function percentile(sorted: number[], fraction: number): number {
    return sorted[
      Math.min(sorted.length - 1, Math.floor(sorted.length * fraction))
    ];
  }

  function describe(deltas: number[]): string {
    const sorted = [...deltas].sort((a, b) => a - b);
    const janky = sorted.filter(delta => delta > 20).length;
    return `moving frames ${sorted.length} median ${percentile(sorted, 0.5).toFixed(1)} p95 ${percentile(sorted, 0.95).toFixed(1)} max ${sorted[sorted.length - 1].toFixed(1)} over 20ms ${janky}`;
  }

  onMount(() => {
    let deltas: number[] = [];
    let previousTime = 0;
    let previousScroll = 0;
    let lastMovement = 0;
    let frame = requestAnimationFrame(function tick(time) {
      const strip = document.querySelector<HTMLElement>(".strip");
      if (strip) {
        const moved = Math.abs(strip.scrollLeft - previousScroll) > 0.05;
        if (moved && previousTime) {
          deltas.push(time - previousTime);
          lastMovement = time;
        }
        previousScroll = strip.scrollLeft;
        if (deltas.length > 0 && time - lastMovement > QUIET_MS) {
          summary = describe(deltas);
          void info(`[frame-probe] ${summary}`);
          deltas = [];
        }
      }
      previousTime = time;
      frame = requestAnimationFrame(tick);
    });
    return () => cancelAnimationFrame(frame);
  });
</script>

<output class="probe">{summary}</output>

<style>
  .probe {
    position: fixed;
    top: 0.25rem;
    left: 0.25rem;
    z-index: 100;
    padding: 0.15rem 0.4rem;
    border-radius: 0.25rem;
    background: rgb(0 0 0 / 0.7);
    color: #8f8;
    font:
      11px/1.2 ui-monospace,
      monospace;
    pointer-events: none;
  }
</style>
