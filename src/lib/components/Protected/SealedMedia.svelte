<script lang="ts">
  import Icon from "$lib/components/Icon.svelte";
  import { lock } from "$lib/assets/icons";

  let { ratio, class: className = "" }: { ratio?: string; class?: string } =
    $props();
</script>

<div
  role="img"
  aria-label="This plain copy needs repair. Unlock the space containing its protected copy once."
  data-sealed-media
  class={[
    "flex w-full items-center justify-center rounded-(--nk-radius-card) border border-white/8 bg-white/4 text-white/55",
    className,
  ]}
  style:aspect-ratio={ratio}
>
  <Icon icon={lock} class="size-8" />
</div>
