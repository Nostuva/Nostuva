<script lang="ts">
  import type { Rect } from "$lib/components/Field/types";
  import type { BackupMode } from "./poses";

  let { rect, mode, lean }: { rect: Rect; mode: BackupMode; lean: boolean } =
    $props();

  const w = $derived(Math.min(rect.w * 0.5, 260));
  const cx = $derived(rect.x + rect.w / 2);
  const cy = $derived(rect.y + rect.h / 2);
  const gathered = $derived(mode !== "idle");
  const edgeOpacity = $derived(gathered ? 0.6 : lean ? 0.28 : 0);
  const floorOpacity = $derived(gathered ? 0.9 : lean ? 0.3 : 0);
</script>

<i
  class="edge"
  class:ready={mode === "exported" || mode === "unfold"}
  style="left:{cx - w / 2}px;top:{cy - w * 0.62}px;width:{w}px;height:{w *
    1.25}px;opacity:{edgeOpacity}"
></i>
<i
  class="floor"
  style="left:{cx - w * 0.7}px;top:{cy + w * 0.62}px;width:{w *
    1.4}px;opacity:{floorOpacity}"
>
  <b class={mode}></b>
</i>

<style>
  .edge {
    position: absolute;
    border-radius: 16px;
    border: 1px solid rgb(191 230 246 / 0.4);
    transition:
      opacity 300ms,
      border-color 300ms,
      box-shadow 500ms ease;
  }

  .edge.ready {
    border-color: rgb(127 208 240 / 0.8);
    box-shadow: 0 0 36px -2px rgb(127 208 240 / 0.35);
  }

  .floor {
    position: absolute;
    height: 2px;
    border-radius: 1px;
    background: rgb(191 230 246 / 0.18);
    transition: opacity 300ms;
    overflow: hidden;
  }

  .floor b {
    display: block;
    width: 100%;
    height: 100%;
    background: var(--nk-cyan);
    transform-origin: left;
    transform: scaleX(0);
  }

  .floor b.export,
  .floor b.verify {
    width: 36%;
    transform: none;
    animation: sweep 1.3s cubic-bezier(0.4, 0, 0.3, 1) infinite;
  }

  .floor b.exported {
    transform: scaleX(1);
    transition: transform 300ms ease-out;
  }

  .floor b.unfold {
    transform-origin: right;
    transform: scaleX(0);
    animation: drain 1.2s cubic-bezier(0.4, 0, 0.2, 1) both;
  }

  @keyframes sweep {
    from {
      transform: translateX(-100%);
    }
    to {
      transform: translateX(280%);
    }
  }

  @keyframes drain {
    from {
      transform: scaleX(1);
    }
    to {
      transform: scaleX(0);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .floor b.export,
    .floor b.verify {
      animation: none;
      width: 100%;
    }

    .floor b.unfold {
      animation: none;
    }
  }
</style>
