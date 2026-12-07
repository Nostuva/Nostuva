<script lang="ts">
  import { onMount } from "svelte";
  import { liftProbe } from "$lib/components/Field";
  import { installMeter, mark, recordFrameGap, recordScript } from "./meter";

  let { children } = $props();

  onMount(() => {
    installMeter();
    liftProbe.frame = (label, ms) => recordScript(label, ms);
    liftProbe.mark = mark;
    let previous = 0;
    let handle = requestAnimationFrame(function tick(now) {
      if (previous) recordFrameGap(now, now - previous);
      previous = now;
      handle = requestAnimationFrame(tick);
    });
    return () => {
      cancelAnimationFrame(handle);
      liftProbe.frame = undefined;
      liftProbe.mark = undefined;
    };
  });
</script>

{@render children()}
