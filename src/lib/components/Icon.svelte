<script lang="ts">
  let { icon, class: className = "size-5" }: { icon: string; class: string } =
    $props();
</script>

<div class={["pointer-events-none shrink-0", className]}>
  {@html icon}
</div>
